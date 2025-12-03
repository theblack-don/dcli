use anyhow::{Context, Result};
use colored::*;
use std::process::Command;

use crate::config::{load_config, ConfigPaths, ConstraintType};
use crate::package::PackageManager;

pub fn run(paths: &ConfigPaths, no_backup: bool) -> Result<()> {
    // Detect AUR helper
    let aur_helper = detect_aur_helper()?;

    println!();
    println!("{}", "=== System Update ===".blue().bold());

    // Create backup unless --no-backup
    if !no_backup {
        let spinner = crate::progress::create_spinner("Backup in progress...");
        spinner.enable_steady_tick(std::time::Duration::from_millis(100));

        let result = create_backup();

        if result.is_ok() {
            spinner.finish_and_clear();
            println!("{}", "✓ Backup created successfully".green());
        } else {
            spinner.finish_and_clear();
            println!("{}", "⚠ Warning: Failed to create backup".yellow());
        }

        result?;
        println!();
    }

    let spinner = crate::progress::create_spinner("Checking for version constraints...");

    let config = load_config(paths)?;
    let pkg_manager = PackageManager::new(paths.clone());
    let declared = pkg_manager.get_declared_packages(&config)?;

    // Collect packages with exact version pins or maximum constraints
    let mut ignore_packages = Vec::new();
    let installed = pkg_manager.get_installed_pacman_packages()?;

    for pkg in &declared {
        // Only check pacman packages
        if !matches!(pkg.package_type, crate::config::PackageType::Pacman) {
            continue;
        }

        // Ignore packages with exact pins or maximum constraints during update
        match pkg.constraint_type {
            ConstraintType::Exact | ConstraintType::Maximum => {
                if pkg.version.is_some() {
                    ignore_packages.push(pkg.name.clone());
                }
            }
            _ => {}
        }
    }

    // Display what will be ignored
    spinner.finish_and_clear();

    if !ignore_packages.is_empty() {
        println!();
        println!(
            "{}",
            "The following packages have version constraints and will NOT be updated:".yellow()
        );
        for pkg in &ignore_packages {
            if let Some(version) = installed.get(pkg) {
                println!("  {} ({})", pkg, version);
            } else {
                println!("  {}", pkg);
            }
        }
        println!();
        println!(
            "{}",
            "These packages are pinned. Use 'dcli unpin <package>' to allow updates.".blue()
        );
        println!();
    } else {
        println!(
            "{}",
            "No version constraints found. All packages will be updated.".green()
        );
        println!();
    }

    // Build command with ignore list
    println!();

    let mut args = vec!["-Syu"];
    let mut ignore_args = Vec::new();

    for pkg in &ignore_packages {
        ignore_args.push(format!("--ignore={}", pkg));
    }

    let ignore_refs: Vec<&str> = ignore_args.iter().map(|s| s.as_str()).collect();
    args.extend(&ignore_refs);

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
    // Check for timeshift
    if Command::new("which")
        .arg("timeshift")
        .output()
        .ok()
        .and_then(|o| if o.status.success() { Some(()) } else { None })
        .is_some()
    {
        return Some("timeshift".to_string());
    }

    // Check for snapper
    if Command::new("which")
        .arg("snapper")
        .output()
        .ok()
        .and_then(|o| if o.status.success() { Some(()) } else { None })
        .is_some()
    {
        return Some("snapper".to_string());
    }

    None
}
