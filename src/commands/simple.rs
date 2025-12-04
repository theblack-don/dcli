use anyhow::{Context, Result};
use colored::*;
use std::collections::HashSet;
use std::fs;
use std::process::Command;

use crate::config::{load_config, ConfigPaths};
use crate::package::PackageManager;

/// Install a package using pacman and add to host config
pub fn install(package: &str, paths: &ConfigPaths) -> Result<()> {
    println!("{} Installing package: {}", "→".blue(), package.green());

    let status = Command::new("sudo")
        .args(["pacman", "-S", package])
        .status()?;

    if status.success() {
        println!("{} Package installed successfully", "✓".green());

        // Add package to host config
        add_package_to_host_config(package, paths)?;

        println!();
        println!(
            "{}",
            "Package installed and added to dcli management".green()
        );
        Ok(())
    } else {
        anyhow::bail!("Failed to install package: {}", package);
    }
}

/// Add a package to the host configuration file
fn add_package_to_host_config(package: &str, paths: &ConfigPaths) -> Result<()> {
    // Load config to get hostname
    let config = load_config(paths)?;
    let hostname = &config.host;
    let host_file = paths.host_packages_file(hostname);

    // Create host file if it doesn't exist
    if !host_file.exists() {
        println!("{} Creating host file: {}", "→".blue(), host_file.display());
        fs::create_dir_all(host_file.parent().unwrap())
            .context("Failed to create hosts directory")?;

        let content = format!(
            r#"# Host-specific packages for {}
description: Packages specific to {}

packages: []
exclude: []
"#,
            hostname, hostname
        );
        fs::write(&host_file, content)
            .with_context(|| format!("Failed to create host file: {}", host_file.display()))?;
    }

    println!();
    println!("{} Adding package to host configuration...", "→".blue());

    // Check if package is already in declared packages
    let pkg_manager = PackageManager::new(paths.clone());
    let declared_packages = pkg_manager.get_declared_packages(&config)?;
    let declared: HashSet<String> = declared_packages.iter().map(|p| p.name.clone()).collect();

    if declared.contains(&package.to_string()) {
        println!("  {} {} already managed by dcli", "✓".green(), package);
        return Ok(());
    }

    // Read the host file
    let content = fs::read_to_string(&host_file)
        .with_context(|| format!("Failed to read host file: {}", host_file.display()))?;

    // Parse YAML
    let mut host_config: serde_yaml::Value = serde_yaml::from_str(&content)
        .with_context(|| format!("Failed to parse host file: {}", host_file.display()))?;

    // Add package to packages array
    if let Some(packages) = host_config.get_mut("packages") {
        if let Some(packages_array) = packages.as_sequence_mut() {
            packages_array.push(serde_yaml::Value::String(package.to_string()));
        }
    }

    // Write back to file
    let updated_content =
        serde_yaml::to_string(&host_config).context("Failed to serialize host config")?;
    fs::write(&host_file, updated_content)
        .with_context(|| format!("Failed to write host file: {}", host_file.display()))?;

    println!(
        "  {} Added {} to {}",
        "✓".green(),
        package,
        host_file.display()
    );

    Ok(())
}

/// Remove a package using pacman
pub fn remove(package: &str) -> Result<()> {
    println!("{} Removing package: {}", "→".blue(), package.yellow());

    let status = Command::new("sudo")
        .args(["pacman", "-R", package])
        .status()?;

    if status.success() {
        println!("{} Package removed successfully", "✓".green());
        Ok(())
    } else {
        anyhow::bail!("Failed to remove package: {}", package);
    }
}

/// Search for a package using AUR helper
pub fn search(package: &str) -> Result<()> {
    // Detect AUR helper
    let aur_helper = if which::which("paru").is_ok() {
        "paru"
    } else if which::which("yay").is_ok() {
        "yay"
    } else {
        anyhow::bail!("No AUR helper found. Please install paru or yay.");
    };

    println!("{} Searching for package: {}", "→".blue(), package.cyan());
    println!("{} Using AUR helper: {}", "→".blue(), aur_helper.green());
    println!();

    let status = Command::new(aur_helper).arg(package).status()?;

    if !status.success() {
        anyhow::bail!("Search failed");
    }

    Ok(())
}
