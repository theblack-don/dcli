use anyhow::{Context, Result};
use colored::*;
use std::collections::HashSet;
use std::io::{self, Write};
use std::process::Command;

use crate::config::{load_config, ConfigPaths};
use crate::package::PackageManager;

pub fn run(paths: &ConfigPaths, dry_run: bool) -> Result<()> {
    println!("{} Loading configuration...", "→".blue());

    let config = load_config(paths)?;
    let host_file = paths.host_packages_file(&config.host);

    println!("{} Scanning installed packages...", "→".blue());

    // Get explicitly installed packages (not dependencies)
    let output = Command::new("pacman")
        .args(["-Qeq"])
        .output()
        .context("Failed to run pacman -Qeq")?;

    if !output.status.success() {
        anyhow::bail!("pacman -Qeq failed");
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let installed_packages: Vec<String> = stdout.lines().map(|s| s.to_string()).collect();

    println!(
        "{} Found {} explicitly installed packages",
        "→".blue(),
        installed_packages.len().to_string().green()
    );

    // Get all declared packages
    let pkg_manager = PackageManager::new(paths.clone());
    let declared = pkg_manager.get_declared_packages(&config)?;

    let declared_names: HashSet<String> = declared
        .iter()
        .filter(|p| matches!(p.package_type, crate::config::PackageType::Pacman))
        .map(|p| p.name.clone())
        .collect();

    println!(
        "{} Found {} packages declared in config",
        "→".blue(),
        declared_names.len().to_string().green()
    );

    // Find unmanaged packages
    let unmanaged: Vec<String> = installed_packages
        .iter()
        .filter(|pkg| !declared_names.contains(*pkg))
        .cloned()
        .collect();

    if unmanaged.is_empty() {
        println!();
        println!(
            "{} All installed packages are already managed by dcli",
            "✓".green()
        );
        return Ok(());
    }

    println!(
        "{} Found {} packages not managed by dcli",
        "→".blue(),
        unmanaged.len().to_string().yellow()
    );
    println!();

    // Display unmanaged packages
    println!("{}", "=== Unmanaged Packages ===".blue().bold());
    println!();
    for pkg in &unmanaged {
        println!("  {}", pkg);
    }
    println!();

    // Dry run mode
    if dry_run {
        println!("{}", "Dry run - no changes made".blue());
        println!();
        println!("These {} packages would be added to:", unmanaged.len());
        println!("  {}", host_file.display());
        return Ok(());
    }

    // Confirm before modifying
    println!(
        "Add these {} packages to {}?",
        unmanaged.len(),
        host_file.display().to_string().cyan()
    );
    print!("[y/N] ");
    io::stdout().flush()?;

    let mut input = String::new();
    io::stdin().read_line(&mut input)?;

    if input.trim().to_lowercase() != "y" {
        println!("{}", "Cancelled".yellow());
        return Ok(());
    }

    // Create host file if it doesn't exist
    if !host_file.exists() {
        println!("{} Creating host file: {}", "→".blue(), host_file.display());
        std::fs::create_dir_all(host_file.parent().unwrap())
            .context("Failed to create hosts directory")?;

        let initial_content = format!(
            "# Host-specific packages for {}\ndescription: Packages specific to {}\n\npackages: []\n",
            config.host, config.host
        );
        std::fs::write(&host_file, initial_content).context("Failed to create host file")?;
    }

    // Load existing host file
    let mut host_list = crate::config::load_package_list(&host_file)?;

    // Get existing package names
    let existing_names: HashSet<String> = host_list
        .packages
        .iter()
        .map(|entry| entry.name().to_string())
        .collect();

    // Add unmanaged packages
    let mut added_count = 0;
    for pkg in &unmanaged {
        if !existing_names.contains(pkg) {
            host_list
                .packages
                .push(crate::config::PackageEntry::Simple(pkg.clone()));
            added_count += 1;
        }
    }

    // Save updated host file
    let yaml = serde_yaml::to_string(&host_list).context("Failed to serialize host file")?;
    std::fs::write(&host_file, yaml).context("Failed to write host file")?;

    println!();
    println!(
        "{} Added {} packages to host configuration",
        "✓".green(),
        added_count.to_string().green()
    );
    println!();
    println!("These packages are now managed by dcli.");
    println!("Host file: {}", host_file.display());

    Ok(())
}
