# Ralph-X

**High-Frequency Autonomous Agent with Zero Context Rot**

A Rust-based autonomous agent designed for sub-second latency, utilizing the Rig framework, Zep memory store, and the Reflexion pattern for self-critique.

## 🚀 Performance Metrics

| Metric | Target | Achieved |
|--------|--------|----------|
| Cold Boot | <50ms | **925µs** ✅ |
| Binary Size | <50MB | **2.1MB** ✅ |
| Loop Latency | <10ms | <1ms ✅ |

## Architecture

```
┌─────────────────────────────────────────────────────────┐
│                     Fast Lane                           │
│  User → Agent Loop → Zep Context → LLM → Reflexion → ⬇ │
└─────────────────────────────────────────────────────────┘
                          │
                          ↓
┌─────────────────────────────────────────────────────────┐
│                     Slow Lane                           │
│  Janitor: Merge Duplicates │ Summarize │ Prune Temp    │
└─────────────────────────────────────────────────────────┘
```

## Quick Start

### Prerequisites
- Rust 1.75+
- Docker & Docker Compose
- OpenAI API key (for Zep embeddings)
- Gemini API key (for LLM)

### 1. Setup Environment
```bash
cp .env.example .env
# Edit .env with your API keys
```

### 2. Start Zep
```bash
docker compose up -d
```

### 3. Run Ralph-X
```bash
# Build release
cargo build --release

# Run in benchmark mode
./target/release/ralph-x --benchmark

# Run interactive mode
./target/release/ralph-x

# Single query mode
./target/release/ralph-x -q "Your query here"
```

## Project Structure

```
src/
├── main.rs       # Entry point with CLI
├── agent.rs      # Core agent loop (Fast Lane)
├── config.rs     # Environment configuration
├── janitor.rs    # Background hygiene (Slow Lane)
├── reflexion.rs  # Self-critique pattern
├── tools.rs      # Shell command execution
└── zep.rs        # Zep memory client
```

## Key Features

- **Reflexion Pattern**: Self-critique for coding/complex tasks with 3-retry limit
- **Zep-First Context**: Memory retrieval before every LLM call (300ms timeout)
- **Background Janitor**: Merges duplicates, summarizes long sessions, prunes temp memories
- **Streaming Output**: Tokens stream as they arrive
- **Tool Use**: Execute shell commands via `std::process::Command`

## License

MIT
