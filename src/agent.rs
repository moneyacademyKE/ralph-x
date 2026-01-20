//! Core Agent Loop
//! 
//! Implements the "Fast Lane" (FR-1.x) with streaming output and Zep-first context.

use anyhow::{Context, Result};
use std::io::{self, BufRead, Write};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::time::timeout;

use crate::config::Config;
use crate::reflexion::{CritiqueResult, Reflexion, TaskType};
use crate::tools;
use crate::zep::{MemoryPayload, ZepClient};

/// The core agent implementing the Fast Lane
pub struct Agent {
    config: Config,
    zep: Arc<ZepClient>,
    session_id: String,
    reflexion: Reflexion,
    last_activity: Instant,
}

impl Agent {
    /// Create a new agent instance
    pub async fn new(config: Config, zep: Arc<ZepClient>, session_id: String) -> Result<Self> {
        // Ensure session exists in Zep
        zep.ensure_session(&session_id).await?;

        let reflexion = Reflexion::new(
            Arc::clone(&zep),
            &session_id,
            config.reflexion_max_retries,
        );

        Ok(Self {
            config,
            zep,
            session_id,
            reflexion,
            last_activity: Instant::now(),
        })
    }

    /// Process a single query (FR-1.x)
    pub async fn process_query(&mut self, query: &str) -> Result<String> {
        let loop_start = Instant::now();
        self.last_activity = Instant::now();

        // FR-1.2: Zep-First Context (200ms budget)
        let context = self.get_zep_context(query).await;

        // Classify task for Reflexion
        let task_type = Reflexion::classify_task(query);
        let needs_critique = Reflexion::needs_critique(&task_type);

        // Build prompt with context
        let system_prompt = if needs_critique {
            Reflexion::get_system_prompt()
        } else {
            "You are a helpful AI assistant."
        };

        let full_prompt = self.build_prompt(system_prompt, &context, query);

        // Execute with potential Reflexion loop
        let response = if needs_critique {
            self.execute_with_reflexion(&full_prompt, query).await?
        } else {
            self.call_llm(&full_prompt).await?
        };

        // Check for tool use requests
        let response = self.handle_tool_calls(&response).await?;

        // Save interaction to memory
        self.save_to_memory(query, &response).await?;

        // Report loop latency
        let loop_time = loop_start.elapsed();
        tracing::debug!("Loop completed in {:?}", loop_time);

        // FR-1.3: Stream output (for non-REPL usage, we already streamed)
        Ok(response)
    }

    /// Run interactive REPL mode
    pub async fn run_interactive(&mut self) -> Result<()> {
        let stdin = io::stdin();
        let mut stdout = io::stdout();

        println!("Ralph-X v{}", env!("CARGO_PKG_VERSION"));
        println!("Type 'exit' or 'quit' to end the session.\n");

        loop {
            print!("> ");
            stdout.flush()?;

            let mut input = String::new();
            stdin.lock().read_line(&mut input)?;
            let input = input.trim();

            if input.is_empty() {
                continue;
            }

            if input == "exit" || input == "quit" {
                println!("Goodbye!");
                break;
            }

            match self.process_query(input).await {
                Ok(response) => {
                    println!("\n{}\n", response);
                }
                Err(e) => {
                    eprintln!("Error: {}\n", e);
                }
            }
        }

        Ok(())
    }

    /// Get context from Zep with timeout fallback (FR-1.2)
    async fn get_zep_context(&self, query: &str) -> String {
        let zep_future = async {
            // Vector search
            let memories = self.zep.search(&self.session_id, query, 5).await.ok();

            // Graph traversal (max 2 hops per PRD)
            let graph = self
                .zep
                .get_graph_context(&self.session_id, query, 2)
                .await
                .ok();

            (memories, graph)
        };

        // Timeout after 300ms (per PRD risk mitigation)
        match timeout(Duration::from_millis(300), zep_future).await {
            Ok((memories, graph)) => {
                let mut context_parts = vec![];

                // Add memory context
                if let Some(mems) = memories {
                    if !mems.is_empty() {
                        context_parts.push("Relevant memories:".to_string());
                        for mem in mems.iter().take(3) {
                            context_parts.push(format!("- {}", mem.content));
                        }
                    }
                }

                // Add graph context
                if let Some(g) = graph {
                    if !g.entities.is_empty() {
                        context_parts.push("\nKnown entities:".to_string());
                        for entity in g.entities.iter().take(5) {
                            context_parts.push(format!("- {} ({})", entity.name, entity.entity_type));
                        }
                    }
                }

                if context_parts.is_empty() {
                    String::new()
                } else {
                    context_parts.join("\n")
                }
            }
            Err(_) => {
                tracing::warn!("Zep timeout, proceeding without context");
                String::new()
            }
        }
    }

    /// Build the full prompt with context
    fn build_prompt(&self, system: &str, context: &str, query: &str) -> String {
        let mut prompt = format!("System: {}\n\n", system);

        if !context.is_empty() {
            prompt.push_str(&format!("Context:\n{}\n\n", context));
        }

        prompt.push_str(&format!("User: {}", query));
        prompt
    }

    /// Execute with Reflexion loop (FR-2.x)
    async fn execute_with_reflexion(&self, prompt: &str, original_query: &str) -> Result<String> {
        let max_retries = self.reflexion.max_retries();
        let mut current_prompt = prompt.to_string();
        let mut attempt = 0;

        loop {
            attempt += 1;

            let response = self.call_llm(&current_prompt).await?;

            match Reflexion::parse_response(&response) {
                CritiqueResult::Pass => {
                    // Extract final output
                    let final_output = Reflexion::extract_final(&response);

                    // If we retried, save a lesson (FR-2.3)
                    if attempt > 1 {
                        let lesson = format!(
                            "For query like '{}', remember to be careful about the previous errors.",
                            original_query.chars().take(50).collect::<String>()
                        );
                        let _ = self.reflexion.save_lesson(&lesson).await;
                    }

                    return Ok(final_output);
                }
                CritiqueResult::Fail { reason } => {
                    if attempt >= max_retries {
                        tracing::warn!(
                            "Max retries ({}) reached, returning last response",
                            max_retries
                        );
                        return Ok(Reflexion::extract_final(&response));
                    }

                    // Re-prompt with critique (hidden from user per FR-2.2)
                    tracing::debug!("Reflexion retry {}: {}", attempt, reason);
                    current_prompt = format!(
                        "{}\n\nPrevious attempt failed: {}\nPlease try again, addressing this issue.",
                        prompt, reason
                    );
                }
            }
        }
    }

    /// Call the LLM (placeholder for rig-core integration)
    async fn call_llm(&self, prompt: &str) -> Result<String> {
        // TODO: Integrate with rig-core when adding actual LLM support
        // For now, return a placeholder response for testing
        
        // This is where we would use:
        // let client = rig::providers::gemini::Client::new(&self.config.gemini_api_key);
        // let agent = client.agent("gemini-2.0-flash").build();
        // agent.prompt(prompt).await
        
        tracing::debug!("LLM prompt length: {} chars", prompt.len());
        
        // Placeholder: Echo the query for testing
        if prompt.contains("User:") {
            let query_start = prompt.rfind("User:").unwrap_or(0);
            let query = &prompt[query_start + 5..];
            Ok(format!("FINAL: [Response to: {}]", query.trim()))
        } else {
            Ok("FINAL: [Agent ready]".to_string())
        }
    }

    /// Handle tool call requests in response
    async fn handle_tool_calls(&self, response: &str) -> Result<String> {
        // Check for shell command requests
        if response.contains("```shell") || response.contains("```bash") {
            // Extract command (simplified parsing)
            let start = response.find("```shell")
                .or_else(|| response.find("```bash"));
            
            if let Some(start) = start {
                let code_start = response[start..].find('\n').map(|i| start + i + 1);
                let code_end = response[start + 4..].find("```").map(|i| start + 4 + i);

                if let (Some(cs), Some(ce)) = (code_start, code_end) {
                    let cmd = response[cs..ce].trim();
                    tracing::info!("Detected shell command: {}", cmd);

                    // Execute the command
                    let output = tools::execute_shell(cmd).await?;
                    
                    // Append output to response
                    return Ok(format!(
                        "{}\n\n**Command Output:**\n```\n{}\n```",
                        response,
                        if output.success { &output.stdout } else { &output.stderr }
                    ));
                }
            }
        }

        Ok(response.to_string())
    }

    /// Save interaction to Zep memory
    async fn save_to_memory(&self, query: &str, response: &str) -> Result<()> {
        // Save user query
        let user_payload = MemoryPayload::new(query, "user");
        self.zep.add_memory(&self.session_id, user_payload).await?;

        // Save assistant response
        let assistant_payload = MemoryPayload::new(response, "assistant");
        self.zep.add_memory(&self.session_id, assistant_payload).await?;

        Ok(())
    }

    /// Get time since last activity (for Janitor idle detection)
    #[allow(dead_code)]
    pub fn idle_duration(&self) -> Duration {
        self.last_activity.elapsed()
    }
}
