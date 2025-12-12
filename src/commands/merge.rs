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
    // Use host-specific system-packages file
    let system_packages_file = paths
        .config_dir
        .join(format!("system-packages-{}.yaml", config.host));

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
        "{} Found {} unmanaged packages",
        "→".blue(),
        unmanaged.len().to_string().yellow()
    );
    println!();

    // Display unmanaged packages
    println!("{}", "=== Unmanaged Packages ===".blue().bold());
    println!();
    println!(
        "{}",
        "These are packages you installed manually (not dependencies):".dimmed()
    );
    println!();
    for pkg in &unmanaged {
        println!("  • {}", pkg);
    }
    println!();

    // Dry run mode
    if dry_run {
        println!("{}", "[DRY RUN - No changes will be made]".yellow());
        println!();
        println!("These {} packages would be added to:", unmanaged.len());
        println!("  {}", system_packages_file.display().to_string().cyan());
        println!();
        println!("{}", "What is system-packages.yaml?".bold());
        println!("  • Auto-loaded during 'dcli sync' (like base.yaml)");
        println!("  • Separate from your declarative config");
        println!("  • Safe - only contains explicit packages (no dependencies)");
        println!("  • You can gradually move packages to modules/host files");
        return Ok(());
    }

    // Safety warning
    println!("{}", "⚠️  Important Safety Information".yellow().bold());
    println!();
    println!("This command captures packages you installed manually. However:");
    println!("  • Review the list carefully before proceeding");
    println!("  • Some packages may be critical to your system");
    println!("  • Removing packages later can break your system");
    println!("  • You are responsible for managing your system");
    println!();
    println!(
        "{}",
        "The dcli author is not responsible for any system issues.".dimmed()
    );
    println!(
        "{}",
        "Always maintain backups and test changes carefully.".dimmed()
    );
    println!();

    // Confirm before modifying
    println!("{}", "What will happen:".bold());
    println!(
        "  • Create/update: {}",
        system_packages_file.display().to_string().cyan()
    );
    println!("  • Add {} unmanaged packages", unmanaged.len());
    println!("  • File is auto-loaded during sync");
    println!();
    print!("Proceed? [y/N] ");
    io::stdout().flush()?;

    let mut input = String::new();
    io::stdin().read_line(&mut input)?;

    if input.trim().to_lowercase() != "y" {
        println!("{}", "Cancelled".yellow());
        return Ok(());
    }

    // Load or create system-packages.yaml
    let mut system_list = if system_packages_file.exists() {
        crate::config::load_package_list(&system_packages_file)?
    } else {
        crate::config::PackageList {
            description: "Packages installed manually on the system (auto-synced by dcli)"
                .to_string(),
            packages: Vec::new(),
            exclude: Vec::new(),
            conflicts: Vec::new(),
            pre_install_hook: None,
            post_install_hook: None,
            hook_behavior: "ask".to_string(),
        }
    };

    // Get existing package names
    let existing_names: HashSet<String> = system_list
        .packages
        .iter()
        .map(|entry| entry.name().to_string())
        .collect();

    // Add unmanaged packages
    let mut added_count = 0;
    for pkg in &unmanaged {
        if !existing_names.contains(pkg) {
            system_list
                .packages
                .push(crate::config::PackageEntry::Simple(pkg.clone()));
            added_count += 1;
        }
    }

    // Sort packages alphabetically for easier reading
    system_list.packages.sort_by(|a, b| a.name().cmp(b.name()));

    // Save updated system-packages.yaml
    let yaml =
        serde_yaml::to_string(&system_list).context("Failed to serialize system-packages.yaml")?;
    std::fs::write(&system_packages_file, yaml).context("Failed to write system-packages.yaml")?;

    println!();
    println!(
        "{} Added {} packages to system-packages.yaml",
        "✓".green(),
        added_count.to_string().green()
    );
    println!();
    println!("{}", "What's next:".bold());
    println!("  • These packages are now managed by dcli");
    println!("  • File: {}", system_packages_file.display());
    println!("  • Auto-loaded during 'dcli sync'");
    println!("  • Gradually move packages to modules/host files for better organization");

    Ok(())
}
