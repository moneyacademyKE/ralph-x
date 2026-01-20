//! Zep Memory Store Client
//! 
//! Implements FR-1.2: Zep-First Context retrieval with 200ms latency budget.

use anyhow::{Context, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Duration;

/// Memory payload structure for Zep (per PRD spec)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryPayload {
    pub content: String,
    pub role: String,
    pub metadata: HashMap<String, String>,
}

impl MemoryPayload {
    pub fn new(content: &str, role: &str) -> Self {
        let mut metadata = HashMap::new();
        metadata.insert("timestamp".to_string(), chrono::Utc::now().to_rfc3339());
        
        Self {
            content: content.to_string(),
            role: role.to_string(),
            metadata,
        }
    }

    pub fn with_tag(mut self, tag: &str) -> Self {
        self.metadata.insert("tag".to_string(), tag.to_string());
        self
    }
}

/// Memory retrieved from Zep
#[derive(Debug, Clone, Deserialize)]
pub struct Memory {
    pub uuid: Option<String>,
    pub content: String,
    pub role: String,
    pub metadata: HashMap<String, String>,
    #[serde(default)]
    pub relevance: f32,
}

/// Graph context from Zep's GraphRAG
#[derive(Debug, Clone, Deserialize, Default)]
pub struct GraphContext {
    pub entities: Vec<Entity>,
    pub relationships: Vec<Relationship>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Entity {
    pub name: String,
    pub entity_type: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Relationship {
    pub source: String,
    pub target: String,
    pub relation_type: String,
}

/// Zep client for memory operations
pub struct ZepClient {
    base_url: String,
    http: Client,
}

impl ZepClient {
    /// Create a new Zep client
    pub fn new(base_url: &str) -> Result<Self> {
        let http = Client::builder()
            .timeout(Duration::from_millis(500))
            .build()
            .context("Failed to create HTTP client")?;

        Ok(Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            http,
        })
    }

    /// Search memories by semantic similarity (FR-1.2)
    pub async fn search(&self, session_id: &str, query: &str, limit: usize) -> Result<Vec<Memory>> {
        let url = format!("{}/api/v1/sessions/{}/memory/search", self.base_url, session_id);

        let response = self
            .http
            .post(&url)
            .json(&serde_json::json!({
                "text": query,
                "limit": limit,
                "search_type": "similarity"
            }))
            .send()
            .await
            .context("Zep search request failed")?;

        if response.status().is_success() {
            let memories: Vec<Memory> = response.json().await.unwrap_or_default();
            Ok(memories)
        } else {
            Ok(vec![])
        }
    }

    /// Add a memory to a session
    pub async fn add_memory(&self, session_id: &str, payload: MemoryPayload) -> Result<()> {
        let url = format!("{}/api/v1/sessions/{}/memory", self.base_url, session_id);

        let response = self
            .http
            .post(&url)
            .json(&serde_json::json!({
                "messages": [payload]
            }))
            .send()
            .await
            .context("Zep add memory request failed")?;

        if !response.status().is_success() {
            tracing::warn!("Failed to add memory to Zep: {:?}", response.status());
        }

        Ok(())
    }

    /// Get graph context via GraphRAG (max 2 hops per PRD)
    pub async fn get_graph_context(&self, session_id: &str, query: &str, max_hops: u8) -> Result<GraphContext> {
        let url = format!("{}/api/v1/sessions/{}/graph", self.base_url, session_id);

        let response = self
            .http
            .post(&url)
            .json(&serde_json::json!({
                "query": query,
                "max_hops": max_hops.min(2)
            }))
            .send()
            .await;

        match response {
            Ok(resp) if resp.status().is_success() => {
                Ok(resp.json().await.unwrap_or_default())
            }
            _ => Ok(GraphContext::default()),
        }
    }

    /// Ensure session exists
    pub async fn ensure_session(&self, session_id: &str) -> Result<()> {
        let url = format!("{}/api/v1/sessions", self.base_url);

        let _ = self
            .http
            .post(&url)
            .json(&serde_json::json!({
                "session_id": session_id
            }))
            .send()
            .await;

        Ok(())
    }

    /// Get all sessions (for Janitor)
    pub async fn list_sessions(&self) -> Result<Vec<String>> {
        let url = format!("{}/api/v1/sessions", self.base_url);

        let response = self.http.get(&url).send().await;

        match response {
            Ok(resp) if resp.status().is_success() => {
                #[derive(Deserialize)]
                struct SessionList {
                    sessions: Vec<SessionInfo>,
                }
                #[derive(Deserialize)]
                struct SessionInfo {
                    session_id: String,
                }

                let list: SessionList = resp.json().await.unwrap_or(SessionList { sessions: vec![] });
                Ok(list.sessions.into_iter().map(|s| s.session_id).collect())
            }
            _ => Ok(vec![]),
        }
    }

    /// Delete memories older than a timestamp (for Janitor pruning)
    pub async fn delete_old_memories(&self, session_id: &str, before: chrono::DateTime<chrono::Utc>) -> Result<usize> {
        // Note: Actual implementation depends on Zep API
        // This is a placeholder for the Janitor's pruning logic
        tracing::debug!(
            "Would delete memories before {} in session {}",
            before,
            session_id
        );
        Ok(0)
    }
}
