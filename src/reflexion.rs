//! Reflexion Critic-Actor Loop
//! 
//! Implements FR-2.x: Self-critique before finalizing complex tasks.

use anyhow::Result;
use std::sync::Arc;

use crate::zep::{MemoryPayload, ZepClient};

/// Task classification for Reflexion triggering
#[derive(Debug, Clone, PartialEq)]
pub enum TaskType {
    Simple,
    Coding,
    Complex,
}

/// Result of critique evaluation
#[derive(Debug)]
pub enum CritiqueResult {
    Pass,
    Fail { reason: String },
}

/// Reflexion loop for self-critique (FR-2.x)
pub struct Reflexion {
    max_retries: u8,
    zep: Arc<ZepClient>,
    session_id: String,
}

impl Reflexion {
    /// Create new Reflexion instance
    pub fn new(zep: Arc<ZepClient>, session_id: &str, max_retries: u8) -> Self {
        Self {
            max_retries: max_retries.min(3), // Hard limit per PRD
            zep,
            session_id: session_id.to_string(),
        }
    }

    /// Classify task type (FR-2.1)
    pub fn classify_task(query: &str) -> TaskType {
        let lower = query.to_lowercase();

        // Complex indicators (check first to avoid false Coding matches)
        let complex_keywords = [
            "analyze", "compare", "evaluate", "design", "architecture",
            "optimize", "performance", "security", "migrate", "integrate",
        ];

        // Coding indicators
        let coding_keywords = [
            "code", "function", "implement", "write", "debug", "fix bug",
            "refactor", "compile", "build", "test", "rust", "python",
            "javascript", "typescript", "async", "struct", "class",
        ];

        for keyword in complex_keywords {
            if lower.contains(keyword) {
                return TaskType::Complex;
            }
        }

        for keyword in coding_keywords {
            if lower.contains(keyword) {
                return TaskType::Coding;
            }
        }

        TaskType::Simple
    }

    /// Check if task requires reflexion (FR-2.1)
    pub fn needs_critique(task_type: &TaskType) -> bool {
        matches!(task_type, TaskType::Coding | TaskType::Complex)
    }

    /// Parse LLM output for critique markers
    pub fn parse_response(response: &str) -> CritiqueResult {
        // Check for CRITIQUE: marker
        if let Some(idx) = response.find("CRITIQUE:") {
            let reason = response[idx + 9..].trim();
            let reason = reason.lines().next().unwrap_or("Unknown reason");
            return CritiqueResult::Fail {
                reason: reason.to_string(),
            };
        }

        // Check for FINAL: marker (explicit pass)
        if response.contains("FINAL:") {
            return CritiqueResult::Pass;
        }

        // Default to pass if no markers (simple responses)
        CritiqueResult::Pass
    }

    /// Extract final code from response
    pub fn extract_final(response: &str) -> String {
        if let Some(idx) = response.find("FINAL:") {
            response[idx + 6..].trim().to_string()
        } else {
            response.to_string()
        }
    }

    /// Save a lesson to memory (FR-2.3)
    pub async fn save_lesson(&self, lesson: &str) -> Result<()> {
        let payload = MemoryPayload::new(
            &format!("LESSON: {}", lesson),
            "system",
        ).with_tag("lesson");

        self.zep.add_memory(&self.session_id, payload).await?;

        tracing::info!("Saved lesson: {}", lesson);
        Ok(())
    }

    /// Get reflexion system prompt (per PRD spec)
    pub fn get_system_prompt() -> &'static str {
        r#"You are a precise and careful AI assistant.

After generating code, strictly evaluate it against the user's constraints.
If it fails validation, output CRITIQUE: [Reason] and regenerate.
If it passes validation, output FINAL: [Code].

Validation checklist:
1. All imports are present
2. All types are correct
3. No undefined variables
4. Logic matches requirements
5. Error handling is complete

Be strict. Only output FINAL when you are 100% confident."#
    }

    /// Maximum retries (hard limit: 3 per PRD)
    pub fn max_retries(&self) -> u8 {
        self.max_retries
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_classify_coding_task() {
        assert_eq!(
            Reflexion::classify_task("Write a function to sort an array"),
            TaskType::Coding
        );
        assert_eq!(
            Reflexion::classify_task("Implement the user authentication"),
            TaskType::Coding
        );
    }

    #[test]
    fn test_classify_complex_task() {
        assert_eq!(
            Reflexion::classify_task("Analyze the system architecture"),
            TaskType::Complex
        );
        assert_eq!(
            Reflexion::classify_task("Design a new API structure"),
            TaskType::Complex
        );
    }

    #[test]
    fn test_classify_simple_task() {
        assert_eq!(
            Reflexion::classify_task("What is the weather today?"),
            TaskType::Simple
        );
    }

    #[test]
    fn test_parse_critique() {
        let response = "CRITIQUE: Missing import for serde";
        assert!(matches!(
            Reflexion::parse_response(response),
            CritiqueResult::Fail { .. }
        ));
    }

    #[test]
    fn test_parse_pass() {
        let response = "FINAL: fn main() {}";
        assert!(matches!(
            Reflexion::parse_response(response),
            CritiqueResult::Pass
        ));
    }
}
