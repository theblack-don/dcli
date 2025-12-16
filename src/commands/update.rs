use anyhow::{Context, Result};
use colored::*;
use std::process::Command;

use crate::config::ConfigPaths;

pub fn run(_paths: &ConfigPaths, no_backup: bool) -> Result<()> {
    // Detect AUR helper
    let aur_helper = detect_aur_helper()?;

    println!();
    println!("{}", "=== System Update ===".blue().bold());

    // Create backup unless --no-backup
    if !no_backup {
        let result = create_backup();

        if result.is_ok() {
            println!("{}", "✓ Backup created successfully".green());
        } else {
            println!("{}", "⚠ Warning: Failed to create backup".yellow());
        }

        result?;
        println!();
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

fn detect_aur_helper() -> Result<String> {
    // Check for paru first (preferred)
    if Command::new("which")
        .arg("paru")
        .output()
        .ok()
        .and_then(|o| if o.status.success() { Some(()) } else { None })
        .is_some()
    {
        return Ok("paru".to_string());
    }

    // Fall back to yay
    if Command::new("which")
        .arg("yay")
        .output()
        .ok()
        .and_then(|o| if o.status.success() { Some(()) } else { None })
        .is_some()
    {
        return Ok("yay".to_string());
    }

    anyhow::bail!("No AUR helper found (paru or yay required)")
}

fn create_backup() -> Result<()> {
    // Detect backup tool
    let backup_tool = detect_backup_tool();

    if backup_tool.is_none() {
        anyhow::bail!("No backup tool found (timeshift or snapper)");
    }

    let tool = backup_tool.unwrap();

    let status = match tool.as_str() {
        "timeshift" => Command::new("sudo")
            .args([
                "timeshift",
                "--create",
                "--comments",
                "dcli update autobackup",
                "--scripted",
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .context("Failed to run timeshift")?,
        "snapper" => {
            // Get snapper config from config file (default: root)
            let snapper_config = "root"; // Could read from config
            Command::new("sudo")
                .args([
                    "snapper",
                    "-c",
                    snapper_config,
                    "create",
                    "-d",
                    "dcli update autobackup",
                ])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .context("Failed to run snapper")?
        }
        _ => return Ok(()),
    };

    if !status.success() {
        anyhow::bail!("Backup creation failed");
    }

    Ok(())
}

fn detect_backup_tool() -> Option<String> {
    // Check for timeshift using which crate (more reliable)
    if which::which("timeshift").is_ok() {
        return Some("timeshift".to_string());
    }

    // Check for snapper
    if which::which("snapper").is_ok() {
        return Some("snapper".to_string());
    }

    None
}

fn is_flatpak_installed() -> bool {
    which::which("flatpak").is_ok()
}
