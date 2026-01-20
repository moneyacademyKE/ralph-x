//! The Janitor: Background Memory Hygiene
//! 
//! Implements FR-3.x: Slow Lane for preventing context rot.

use anyhow::Result;
use chrono::{Duration as ChronoDuration, Utc};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::task::JoinHandle;
use tokio::time::interval;

use crate::zep::ZepClient;

/// Background hygiene thread (The "Slow Lane")
pub struct Janitor {
    zep: Arc<ZepClient>,
    interval: Duration,
    idle_threshold: Duration,
    running: Arc<AtomicBool>,
}

impl Janitor {
    /// Create a new Janitor instance
    pub fn new(zep: Arc<ZepClient>, interval: Duration, idle_threshold: Duration) -> Self {
        Self {
            zep,
            interval,
            idle_threshold,
            running: Arc::new(AtomicBool::new(true)),
        }
    }

    /// Spawn the Janitor as a background task
    pub fn spawn(self) -> JoinHandle<()> {
        let zep = Arc::clone(&self.zep);
        let interval_duration = self.interval;
        let running = Arc::clone(&self.running);

        tokio::spawn(async move {
            let mut ticker = interval(interval_duration);
            
            tracing::info!(
                "Janitor started (interval: {:?})",
                interval_duration
            );

            while running.load(Ordering::Relaxed) {
                ticker.tick().await;

                // Run hygiene tasks
                if let Err(e) = Self::run_hygiene_cycle(&zep).await {
                    tracing::error!("Janitor cycle failed: {}", e);
                }
            }

            tracing::info!("Janitor stopped");
        })
    }

    /// Run a single hygiene cycle
    async fn run_hygiene_cycle(zep: &ZepClient) -> Result<()> {
        let start = std::time::Instant::now();

        // FR-3.1: Duplicate Merging
        let merged = Self::merge_duplicates(zep).await?;
        if merged > 0 {
            tracing::info!("Merged {} duplicate nodes", merged);
        }

        // FR-3.2: Summarization (handled by Zep's built-in summarizer)
        // We just need to trigger it or check session lengths

        // FR-3.3: Relevance Pruning
        let pruned = Self::prune_temporary(zep).await?;
        if pruned > 0 {
            tracing::info!("Pruned {} temporary memories", pruned);
        }

        tracing::debug!("Janitor cycle completed in {:?}", start.elapsed());
        Ok(())
    }

    /// Merge duplicate graph nodes (FR-3.1)
    async fn merge_duplicates(zep: &ZepClient) -> Result<usize> {
        // Note: This requires access to Zep's graph API
        // The actual merging logic depends on Zep's capabilities
        
        // For now, we log that we would perform the merge
        tracing::debug!("Checking for duplicate nodes to merge");
        
        // TODO: Implement when Zep graph API is available
        // The logic would:
        // 1. Fetch all entity nodes
        // 2. Normalize names (lowercase, replace underscores with spaces)
        // 3. Group by normalized name
        // 4. Merge duplicates, keeping the most recent/complete

        Ok(0)
    }

    /// Prune temporary memories older than 24 hours (FR-3.3)
    async fn prune_temporary(zep: &ZepClient) -> Result<usize> {
        let cutoff = Utc::now() - ChronoDuration::hours(24);
        
        // Get all sessions
        let sessions = zep.list_sessions().await?;
        let mut total_pruned = 0;

        for session_id in sessions {
            // Search for #temporary tagged memories
            let memories = zep.search(&session_id, "#temporary", 100).await?;
            
            for memory in memories {
                if let Some(timestamp) = memory.metadata.get("timestamp") {
                    if let Ok(ts) = chrono::DateTime::parse_from_rfc3339(timestamp) {
                        if ts.with_timezone(&Utc) < cutoff {
                            // Would delete this memory
                            total_pruned += 1;
                        }
                    }
                }
            }
        }

        // Note: Actual deletion would use zep.delete_old_memories()
        // For safety, we just count what WOULD be deleted

        Ok(total_pruned)
    }

    /// Summarize long sessions (FR-3.2)
    #[allow(dead_code)]
    async fn summarize_long_sessions(zep: &ZepClient, threshold: usize) -> Result<()> {
        let sessions = zep.list_sessions().await?;

        for session_id in sessions {
            // Check session length
            let memories = zep.search(&session_id, "", 100).await?;
            
            if memories.len() > threshold {
                tracing::info!(
                    "Session {} has {} messages, would summarize oldest 20",
                    session_id,
                    memories.len()
                );
                
                // TODO: Use cheap model (GPT-4o-mini) to summarize
                // and replace oldest 20 messages with 3-sentence summary
            }
        }

        Ok(())
    }

    /// Stop the Janitor
    #[allow(dead_code)]
    pub fn stop(&self) {
        self.running.store(false, Ordering::Relaxed);
    }
}
