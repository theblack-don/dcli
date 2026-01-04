use anyhow::{Context, Result};
use colored::*;
use std::process::Command;

use crate::config::{load_config, resolve_aur_helper, ConfigPaths};

pub fn run(paths: &ConfigPaths, no_backup: bool) -> Result<()> {
    // Load config and resolve AUR helper
    let config = load_config(paths)?;
    let aur_helper = resolve_aur_helper(&config)?;

    println!();
    println!("{}", "=== System Update ===".blue().bold());

    // Create backup unless --no-backup
    if !no_backup {
        match crate::commands::backup::create_backup_if_enabled(
            paths,
            "update",
            "dcli update autobackup",
        ) {
            Ok(true) => {
                println!("{}", "✓ System backup created successfully".green());
                println!();
            }
            Ok(false) => {
                // Backup disabled in config
                println!("{}", "System backup disabled in configuration".dimmed());
                println!();
            }
            Err(e) => {
                println!(
                    "{}",
                    format!("⚠ Warning: Failed to create system backup: {}", e).yellow()
                );
                println!("{}", "  Continuing with update...".yellow());
                println!();
            }
        }
    }

    // Run system update
    let args = vec!["-Syu"];

    // Execute update with interactive mode to allow user to resolve conflicts
    let status = Command::new(&aur_helper)
        .args(&args)
        .stdin(std::process::Stdio::inherit())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::inherit())
        .status()
        .context(format!("Failed to run {} -Syu", aur_helper))?;

    // Show completion message
    println!();
    if status.success() {
        println!("{}", "✓ System update complete!".green());
    } else {
        println!("{}", "⚠ System update completed with errors".yellow());
        anyhow::bail!("Update failed");
    }

    // Update flatpak if installed
    if is_flatpak_installed() {
        println!();
        println!("{}", "=== Flatpak Update ===".blue().bold());

        let flatpak_status = Command::new("flatpak")
            .args(["update", "-y"])
            .stdin(std::process::Stdio::inherit())
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit())
            .status()
            .context("Failed to run flatpak update")?;

        println!();
        if flatpak_status.success() {
            println!("{}", "✓ Flatpak update complete!".green());
        } else {
            println!("{}", "⚠ Flatpak update completed with errors".yellow());
        }
    }

    Ok(())
}

fn is_flatpak_installed() -> bool {
    which::which("flatpak").is_ok()
}
