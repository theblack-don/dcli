use anyhow::{Context, Result};
use colored::*;
use std::collections::HashSet;
use std::fs;
use std::process::Command;

use crate::config::{load_config, ConfigPaths};
use crate::package::PackageManager;

/// Install a package using the configured AUR helper and add to host config
pub fn install(package: &str, paths: &ConfigPaths) -> Result<()> {
    println!("{} Installing package: {}", "→".blue(), package.green());

    // Load config and resolve AUR helper
    let config = load_config(paths)?;
    let aur_helper = crate::config::resolve_aur_helper(&config)?;

    let status = Command::new(&aur_helper)
        .args(["-S", package])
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

/// Add a package to the declared-packages.yaml file (supports both old and new structure)
fn add_package_to_host_config(package: &str, paths: &ConfigPaths) -> Result<()> {
    // Determine the correct path for declared-packages.yaml based on structure
    // New structure: modules/declared-packages.yaml
    // Old structure: packages/modules/declared-packages.yaml
    let modules_dir = paths.modules_dir();
    let declared_packages_file = modules_dir.join("declared-packages.yaml");

    // Load config to check if package is already declared
    let config = load_config(paths)?;

    println!();
    println!("{} Adding package to configuration...", "→".blue());

    // Check if package is already in declared packages
    let pkg_manager = PackageManager::new(paths.clone());
    let declared_packages = pkg_manager.get_declared_packages(&config)?;
    let declared: HashSet<String> = declared_packages.iter().map(|p| p.name.clone()).collect();

    if declared.contains(&package.to_string()) {
        println!("  {} {} already managed by dcli", "✓".green(), package);
        return Ok(());
    }

    // Create declared-packages.yaml if it doesn't exist
    if !declared_packages_file.exists() {
        println!(
            "{} Creating declared-packages file: {}",
            "→".blue(),
            declared_packages_file.display()
        );
        fs::create_dir_all(declared_packages_file.parent().unwrap())
            .context("Failed to create modules directory")?;

        let content = r#"# Manually installed packages via dcli install/search
description: Packages installed via dcli install or dcli search commands

packages: []
"#;
        fs::write(&declared_packages_file, content).with_context(|| {
            format!(
                "Failed to create declared-packages file: {}",
                declared_packages_file.display()
            )
        })?;
    }

    // Read the declared-packages file
    let content = fs::read_to_string(&declared_packages_file).with_context(|| {
        format!(
            "Failed to read declared-packages file: {}",
            declared_packages_file.display()
        )
    })?;

    // Parse YAML
    let mut pkg_config: serde_yaml::Value = serde_yaml::from_str(&content).with_context(|| {
        format!(
            "Failed to parse declared-packages file: {}",
            declared_packages_file.display()
        )
    })?;

    // Add package to packages array
    if let Some(packages) = pkg_config.get_mut("packages") {
        if let Some(packages_array) = packages.as_sequence_mut() {
            packages_array.push(serde_yaml::Value::String(package.to_string()));
        }
    }

    // Write back to file
    let updated_content =
        serde_yaml::to_string(&pkg_config).context("Failed to serialize package config")?;
    fs::write(&declared_packages_file, updated_content).with_context(|| {
        format!(
            "Failed to write declared-packages file: {}",
            declared_packages_file.display()
        )
    })?;

    println!(
        "  {} Added {} to {}",
        "✓".green(),
        package,
        declared_packages_file.display()
    );

    Ok(())
}

/// Remove a package using the configured AUR helper and remove from host config
pub fn remove(package: &str, paths: &ConfigPaths) -> Result<()> {
    println!("{} Removing package: {}", "→".blue(), package.yellow());

    // Load config and resolve AUR helper
    let config = load_config(paths)?;
    let aur_helper = crate::config::resolve_aur_helper(&config)?;

    let status = Command::new(&aur_helper)
        .args(["-R", package])
        .status()?;

    if status.success() {
        println!("{} Package removed successfully", "✓".green());

        // Remove package from host config
        remove_package_from_host_config(package, paths)?;

        println!();
        println!(
            "{}",
            "Package removed and removed from dcli management".green()
        );
        Ok(())
    } else {
        anyhow::bail!("Failed to remove package: {}", package);
    }
}

/// Remove a package from the declared-packages.yaml file
fn remove_package_from_host_config(package: &str, paths: &ConfigPaths) -> Result<()> {
    let modules_dir = paths.modules_dir();
    let declared_packages_file = modules_dir.join("declared-packages.yaml");

    // Check if declared-packages.yaml exists
    if !declared_packages_file.exists() {
        println!(
            "  {} No declared-packages file found, nothing to remove",
            "→".blue()
        );
        return Ok(());
    }

    println!();
    println!("{} Removing package from configuration...", "→".blue());

    // Read the declared-packages file
    let content = fs::read_to_string(&declared_packages_file).with_context(|| {
        format!(
            "Failed to read declared-packages file: {}",
            declared_packages_file.display()
        )
    })?;

    // Parse YAML
    let mut pkg_config: serde_yaml::Value = serde_yaml::from_str(&content).with_context(|| {
        format!(
            "Failed to parse declared-packages file: {}",
            declared_packages_file.display()
        )
    })?;

    // Remove package from packages array
    let mut removed = false;
    if let Some(packages) = pkg_config.get_mut("packages") {
        if let Some(packages_array) = packages.as_sequence_mut() {
            // Find and remove the package
            if let Some(pos) = packages_array
                .iter()
                .position(|p| p.as_str() == Some(package))
            {
                packages_array.remove(pos);
                removed = true;
            }
        }
    }

    if !removed {
        println!(
            "  {} Package {} not found in {}",
            "→".blue(),
            package,
            declared_packages_file.display()
        );
        return Ok(());
    }

    // Write back to file
    let updated_content =
        serde_yaml::to_string(&pkg_config).context("Failed to serialize package config")?;
    fs::write(&declared_packages_file, updated_content).with_context(|| {
        format!(
            "Failed to write declared-packages file: {}",
            declared_packages_file.display()
        )
    })?;

    println!(
        "  {} Removed {} from {}",
        "✓".green(),
        package,
        declared_packages_file.display()
    );

    Ok(())
}
