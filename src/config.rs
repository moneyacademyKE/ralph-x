//! Configuration management for Ralph-X

use anyhow::{Context, Result};
use std::time::Duration;

/// Ralph-X configuration loaded from environment
#[derive(Debug, Clone)]
pub struct Config {
    /// Zep API URL
    pub zep_api_url: String,

    /// Primary LLM API key (Gemini)
    pub gemini_api_key: String,

    /// OpenAI API key (for embeddings fallback)
    pub openai_api_key: Option<String>,

    /// Maximum time to wait for Zep response
    pub zep_timeout: Duration,

    /// Maximum Reflexion retry attempts
    pub reflexion_max_retries: u8,

    /// Janitor interval
    pub janitor_interval: Duration,

    /// Idle threshold before Janitor runs
    pub idle_threshold: Duration,
}

impl Config {
    /// Load configuration from environment variables
    pub fn from_env() -> Result<Self> {
        // Load .env file if present
        dotenvy::dotenv().ok();

        let zep_api_url = std::env::var("ZEP_API_URL")
            .unwrap_or_else(|_| "http://localhost:8000".to_string());

        let gemini_api_key = std::env::var("GEMINI_API_KEY")
            .context("GEMINI_API_KEY environment variable required")?;

        let openai_api_key = std::env::var("OPENAI_API_KEY").ok();

        let zep_timeout_ms: u64 = std::env::var("ZEP_TIMEOUT_MS")
            .unwrap_or_else(|_| "300".to_string())
            .parse()
            .unwrap_or(300);

        let reflexion_max_retries: u8 = std::env::var("REFLEXION_MAX_RETRIES")
            .unwrap_or_else(|_| "3".to_string())
            .parse()
            .unwrap_or(3);

        let janitor_interval_mins: u64 = std::env::var("JANITOR_INTERVAL_MINS")
            .unwrap_or_else(|_| "10".to_string())
            .parse()
            .unwrap_or(10);

        let idle_threshold_mins: u64 = std::env::var("IDLE_THRESHOLD_MINS")
            .unwrap_or_else(|_| "5".to_string())
            .parse()
            .unwrap_or(5);

        Ok(Self {
            zep_api_url,
            gemini_api_key,
            openai_api_key,
            zep_timeout: Duration::from_millis(zep_timeout_ms),
            reflexion_max_retries,
            janitor_interval: Duration::from_secs(janitor_interval_mins * 60),
            idle_threshold: Duration::from_secs(idle_threshold_mins * 60),
        })
    }
}
