//! Ralph-X: High-Frequency Autonomous Agent
//! 
//! A Rust-based agent designed for sub-second latency and zero context rot.

mod agent;
mod config;
mod janitor;
mod reflexion;
mod tools;
mod zep;

use anyhow::Result;
use clap::Parser;
use std::sync::Arc;
use std::time::Instant;
use tracing::{info, Level};
use tracing_subscriber::FmtSubscriber;

use crate::agent::Agent;
use crate::config::Config;
use crate::janitor::Janitor;
use crate::zep::ZepClient;

#[derive(Parser, Debug)]
#[command(name = "ralph-x")]
#[command(about = "High-frequency autonomous agent with zero context rot")]
#[command(version)]
struct Args {
    /// Run in benchmark mode (measure cold boot time)
    #[arg(long)]
    benchmark: bool,

    /// Single query mode (non-interactive)
    #[arg(short, long)]
    query: Option<String>,

    /// Session ID for memory persistence
    #[arg(short, long, default_value = "default")]
    session: String,
}

#[tokio::main]
async fn main() -> Result<()> {
    let boot_start = Instant::now();

    // Parse CLI args
    let args = Args::parse();

    // Initialize tracing
    let subscriber = FmtSubscriber::builder()
        .with_max_level(Level::INFO)
        .with_target(false)
        .compact()
        .finish();
    tracing::subscriber::set_global_default(subscriber)?;

    // Load configuration
    let config = Config::from_env()?;

    // Report boot time if benchmarking
    let boot_time = boot_start.elapsed();
    if args.benchmark {
        println!("Cold boot time: {:?}", boot_time);
        return Ok(());
    }

    info!("Ralph-X booted in {:?}", boot_time);

    // Initialize Zep client
    let zep = Arc::new(ZepClient::new(&config.zep_api_url)?);

    // Spawn the Janitor (Slow Lane)
    let janitor = Janitor::new(
        Arc::clone(&zep),
        config.janitor_interval,
        config.idle_threshold,
    );
    let _janitor_handle = janitor.spawn();

    // Create agent
    let mut agent = Agent::new(config, Arc::clone(&zep), args.session).await?;

    // Run agent loop
    if let Some(query) = args.query {
        // Single query mode
        agent.process_query(&query).await?;
    } else {
        // Interactive REPL mode
        agent.run_interactive().await?;
    }

    Ok(())
}
