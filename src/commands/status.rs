use anyhow::Result;
use colored::*;
use serde::Serialize;

use crate::config::{load_config, ConfigPaths};
use crate::package::PackageManager;

#[derive(Serialize)]
struct StatusOutput {
    configuration: ConfigInfo,
    enabled_modules: Vec<String>,
    declared_packages: PackageStats,
    installed_packages: InstalledStats,
    version_constraints: ConstraintStats,
}

#[derive(Serialize)]
struct ConfigInfo {
    host: String,
    config_dir: String,
    backup_tool: String,
    flatpak_scope: String,
}

#[derive(Serialize)]
struct PackageStats {
    pacman: usize,
    flatpak: usize,
    total: usize,
}

#[derive(Serialize)]
struct InstalledStats {
    pacman: usize,
}

#[derive(Serialize)]
struct ConstraintStats {
    pinned: usize,
}

pub fn run(paths: &ConfigPaths, json: bool) -> Result<()> {
    // Load configuration
    let config = load_config(paths)?;

    // Get declared packages
    let pkg_manager = PackageManager::new(paths.clone());
    let declared = pkg_manager.get_declared_packages(&config)?;

    let pacman_count = declared
        .iter()
        .filter(|p| matches!(p.package_type, crate::config::PackageType::Pacman))
        .count();
    let flatpak_count = declared
        .iter()
        .filter(|p| matches!(p.package_type, crate::config::PackageType::Flatpak))
        .count();

    // Check installed packages
    let installed = pkg_manager.get_installed_pacman_packages()?;

    // Count packages with version constraints
    let pinned_count = declared
        .iter()
        .filter(|p| !matches!(p.constraint_type, crate::config::ConstraintType::Latest))
        .count();

    if json {
        // Output JSON format
        let output = StatusOutput {
            configuration: ConfigInfo {
                host: config.host.clone(),
                config_dir: paths.config_dir.display().to_string(),
                backup_tool: config
                    .backup_tool
                    .as_deref()
                    .unwrap_or("auto-detect")
                    .to_string(),
                flatpak_scope: format!("{:?}", config.flatpak_scope),
            },
            enabled_modules: config.enabled_modules.clone(),
            declared_packages: PackageStats {
                pacman: pacman_count,
                flatpak: flatpak_count,
                total: declared.len(),
            },
            installed_packages: InstalledStats {
                pacman: installed.len(),
            },
            version_constraints: ConstraintStats {
                pinned: pinned_count,
            },
        };
        println!("{}", serde_json::to_string_pretty(&output)?);
    } else {
        // Human-readable format
        println!("{}", "=== dcli Status ===".blue().bold());
        println!();

        // Display configuration
        println!("{}", "Configuration:".cyan().bold());
        println!("  Host: {}", config.host.green());
        println!("  Config directory: {}", paths.config_dir.display());
        println!(
            "  Backup tool: {}",
            config
                .backup_tool
                .as_deref()
                .unwrap_or("auto-detect")
                .yellow()
        );
        println!(
            "  Flatpak scope: {}",
            format!("{:?}", config.flatpak_scope).yellow()
        );
        println!();

        // Display enabled modules
        if config.enabled_modules.is_empty() {
            println!("{}", "Enabled modules: None".yellow());
        } else {
            println!(
                "{} ({})",
                "Enabled modules:".cyan().bold(),
                config.enabled_modules.len()
            );
            for module in &config.enabled_modules {
                println!("  {} {}", "✓".green(), module.blue());
            }
        }
        println!();

        println!("{}", "Declared packages:".cyan().bold());
        println!("  Pacman packages: {}", pacman_count.to_string().green());
        println!("  Flatpak packages: {}", flatpak_count.to_string().green());
        println!("  Total: {}", declared.len().to_string().green().bold());
        println!();

        println!("{}", "Installed packages:".cyan().bold());
        println!("  Pacman packages: {}", installed.len().to_string().green());

        if pinned_count > 0 {
            println!();
            println!("{}", "Version constraints:".cyan().bold());
            println!("  Pinned packages: {}", pinned_count.to_string().yellow());
        }
    }

    Ok(())
}
