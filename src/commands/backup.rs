use anyhow::{Context, Result};
use colored::*;
use std::process::Command;

use crate::config::ConfigPaths;

/// Get the configured or detected backup tool
fn get_backup_tool(paths: &ConfigPaths) -> Result<String> {
    // Check config file for backup_tool setting
    if let Ok(config) = crate::config::load_config(paths) {
        if let Some(tool) = config.backup_tool {
            // Verify the configured tool is installed
            if which::which(&tool).is_ok() {
                return Ok(tool);
            } else {
                eprintln!(
                    "{}",
                    format!("Warning: Configured backup tool '{}' not found", tool).yellow()
                );
            }
        }
    }

    // Auto-detect
    if which::which("timeshift").is_ok() {
        Ok("timeshift".to_string())
    } else if which::which("snapper").is_ok() {
        Ok("snapper".to_string())
    } else {
        anyhow::bail!("No backup tool found. Please install timeshift or snapper.");
    }
}

/// Get snapper configuration to use
fn get_snapper_config() -> String {
    // Try to read from snapper configs
    let output = Command::new("snapper").args(["list-configs"]).output();

    if let Ok(output) = output {
        if output.status.success() {
            let configs = String::from_utf8_lossy(&output.stdout);
            // Look for "root" config first, otherwise use first available
            for line in configs.lines().skip(2) {
                // Skip header lines
                let parts: Vec<&str> = line.split_whitespace().collect();
                if !parts.is_empty() {
                    let config_name = parts[0];
                    if config_name == "root" {
                        return config_name.to_string();
                    }
                }
            }
            // If no "root" config, use first available
            for line in configs.lines().skip(2) {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if !parts.is_empty() {
                    return parts[0].to_string();
                }
            }
        }
    }

    // Default to "root"
    "root".to_string()
}

/// Create a backup snapshot
pub fn create(paths: &ConfigPaths) -> Result<()> {
    let backup_tool = get_backup_tool(paths)?;

    let spinner = crate::progress::create_spinner(&format!("Creating {} snapshot...", backup_tool));

    match backup_tool.as_str() {
        "timeshift" => {
            let status = Command::new("sudo")
                .args([
                    "timeshift",
                    "--create",
                    "--comments",
                    "dcli backup (manual)",
                ])
                .status()?;

            if status.success() {
                spinner.finish_with_message("✓ Snapshot created successfully");
                Ok(())
            } else {
                spinner.finish_with_message("✗ Failed to create snapshot");
                anyhow::bail!("Failed to create timeshift snapshot");
            }
        }
        "snapper" => {
            let config = get_snapper_config();
            let status = Command::new("sudo")
                .args([
                    "snapper",
                    "-c",
                    &config,
                    "create",
                    "-d",
                    "dcli backup (manual)",
                ])
                .status()?;

            if status.success() {
                spinner.finish_with_message("✓ Snapshot created successfully");
                Ok(())
            } else {
                spinner.finish_with_message("✗ Failed to create snapshot");
                anyhow::bail!("Failed to create snapper snapshot");
            }
        }
        _ => anyhow::bail!("Unknown backup tool: {}", backup_tool),
    }
}

/// List backup snapshots
pub fn list(paths: &ConfigPaths) -> Result<()> {
    let backup_tool = get_backup_tool(paths)?;

    match backup_tool.as_str() {
        "timeshift" => {
            let status = Command::new("sudo")
                .args(["timeshift", "--list"])
                .status()?;

            if !status.success() {
                anyhow::bail!("Failed to list timeshift snapshots");
            }
        }
        "snapper" => {
            let config = get_snapper_config();
            let status = Command::new("sudo")
                .args(["snapper", "-c", &config, "list"])
                .status()?;

            if !status.success() {
                anyhow::bail!("Failed to list snapper snapshots");
            }
        }
        _ => anyhow::bail!("Unknown backup tool: {}", backup_tool),
    }

    Ok(())
}

/// Restore from a backup snapshot
pub fn restore(paths: &ConfigPaths, snapshot: Option<String>) -> Result<()> {
    let backup_tool = get_backup_tool(paths)?;

    match backup_tool.as_str() {
        "timeshift" => {
            let mut args = vec!["timeshift", "--restore"];

            if let Some(snap) = snapshot.as_ref() {
                args.push("--snapshot");
                args.push(snap);
            }

            let status = Command::new("sudo").args(&args).status()?;

            if !status.success() {
                anyhow::bail!("Failed to restore timeshift snapshot");
            }
        }
        "snapper" => {
            let config = get_snapper_config();

            if let Some(snap) = snapshot {
                let spinner = crate::progress::create_spinner(&format!(
                    "Restoring snapshot {} using snapper...",
                    snap
                ));

                let range = format!("{}..0", snap);
                let status = Command::new("sudo")
                    .args(["snapper", "-c", &config, "undochange", &range])
                    .status()?;

                if status.success() {
                    spinner.finish_with_message("✓ Snapshot restored successfully");
                } else {
                    spinner.finish_with_message("✗ Failed to restore snapshot");
                    anyhow::bail!("Failed to restore snapper snapshot");
                }
            } else {
                println!(
                    "{}",
                    "Snapper requires a snapshot number to restore.".yellow()
                );
                println!("Usage: dcli restore <snapshot-number>");
                println!();
                println!("Available snapshots:");

                Command::new("sudo")
                    .args(["snapper", "-c", &config, "list"])
                    .status()?;

                anyhow::bail!("No snapshot specified");
            }
        }
        _ => anyhow::bail!("Unknown backup tool: {}", backup_tool),
    }

    Ok(())
}

/// Delete a backup snapshot
pub fn delete(paths: &ConfigPaths, snapshot: String) -> Result<()> {
    let backup_tool = get_backup_tool(paths)?;

    println!(
        "{} Deleting {} snapshot {}...",
        "→".blue(),
        backup_tool,
        snapshot.yellow()
    );

    match backup_tool.as_str() {
        "timeshift" => {
            let status = Command::new("sudo")
                .args(["timeshift", "--delete", "--snapshot", &snapshot])
                .status()?;

            if status.success() {
                println!("{} Snapshot deleted successfully", "✓".green());
                Ok(())
            } else {
                anyhow::bail!("Failed to delete timeshift snapshot");
            }
        }
        "snapper" => {
            let config = get_snapper_config();
            let status = Command::new("sudo")
                .args(["snapper", "-c", &config, "delete", &snapshot])
                .status()?;

            if status.success() {
                println!("{} Snapshot deleted successfully", "✓".green());
                Ok(())
            } else {
                anyhow::bail!("Failed to delete snapper snapshot");
            }
        }
        _ => anyhow::bail!("Unknown backup tool: {}", backup_tool),
    }
}

/// Check backup configuration
pub fn check_config(paths: &ConfigPaths) -> Result<()> {
    println!("{}", "=== Backup Configuration ===".blue().bold());
    println!();

    match get_backup_tool(paths) {
        Ok(tool) => {
            println!("{} Backup tool: {}", "✓".green(), tool.green());

            match tool.as_str() {
                "timeshift" => {
                    println!();
                    println!("Timeshift status:");
                    let _ = Command::new("sudo").args(["timeshift", "--list"]).status();
                }
                "snapper" => {
                    let config = get_snapper_config();
                    println!("{} Snapper config: {}", "→".blue(), config.cyan());
                    println!();
                    println!("Snapper configurations:");
                    let _ = Command::new("snapper").args(["list-configs"]).status();
                }
                _ => {}
            }
        }
        Err(e) => {
            println!("{} {}", "✗".red(), e);
            println!();
            println!("Please install either timeshift or snapper:");
            println!("  sudo pacman -S timeshift");
            println!("  sudo pacman -S snapper");
        }
    }

    Ok(())
}
