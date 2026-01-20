//! Shell Tool Execution
//! 
//! Implements FR-1.4: Tool use via std::process::Command

use anyhow::{Context, Result};
use std::process::{Command, Output, Stdio};
use std::time::Duration;
use tokio::time::timeout;

/// Output from a shell command
#[derive(Debug)]
pub struct CommandOutput {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
    pub success: bool,
}

impl From<Output> for CommandOutput {
    fn from(output: Output) -> Self {
        Self {
            stdout: String::from_utf8_lossy(&output.stdout).to_string(),
            stderr: String::from_utf8_lossy(&output.stderr).to_string(),
            exit_code: output.status.code().unwrap_or(-1),
            success: output.status.success(),
        }
    }
}

/// Execute a shell command with safety guards
pub async fn execute_shell(cmd: &str) -> Result<CommandOutput> {
    // Safety: Log all commands
    tracing::info!("Executing shell command: {}", cmd);

    // Own the string before moving into spawn_blocking
    let cmd_owned = cmd.to_string();

    // Run with timeout
    let result = timeout(Duration::from_secs(30), async {
        tokio::task::spawn_blocking(move || {
            // Use shell to execute
            let output = if cfg!(target_os = "windows") {
                Command::new("cmd")
                    .args(["/C", &cmd_owned])
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .output()
            } else {
                Command::new("sh")
                    .args(["-c", &cmd_owned])
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .output()
            };

            output
        })
        .await
    })
    .await
    .context("Command timed out")?
    .context("Command spawn failed")?
    .context("Command execution failed")?;

    let output = CommandOutput::from(result);

    if !output.success {
        tracing::warn!(
            "Command failed (exit {}): {}",
            output.exit_code,
            output.stderr.trim()
        );
    }

    Ok(output)
}

/// Execute a command and return only stdout
pub async fn execute_shell_stdout(cmd: &str) -> Result<String> {
    let output = execute_shell(cmd).await?;
    
    if output.success {
        Ok(output.stdout)
    } else {
        anyhow::bail!("Command failed: {}", output.stderr)
    }
}

/// Check if a command exists on the system
pub async fn command_exists(cmd: &str) -> bool {
    let check_cmd = if cfg!(target_os = "windows") {
        format!("where {}", cmd)
    } else {
        format!("which {}", cmd)
    };

    execute_shell(&check_cmd)
        .await
        .map(|o| o.success)
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_execute_echo() {
        let output = execute_shell("echo hello").await.unwrap();
        assert!(output.success);
        assert!(output.stdout.contains("hello"));
    }

    #[tokio::test]
    async fn test_execute_failure() {
        let output = execute_shell("exit 1").await.unwrap();
        assert!(!output.success);
        assert_eq!(output.exit_code, 1);
    }

    #[tokio::test]
    async fn test_command_exists() {
        // 'ls' or 'dir' should exist
        let cmd = if cfg!(target_os = "windows") {
            "cmd"
        } else {
            "ls"
        };
        assert!(command_exists(cmd).await);
    }
}
