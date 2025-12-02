use anyhow::{Context, Result};
use colored::*;
use serde_json::{json, Value};
use std::process::Command;

use crate::config::{load_config, ConfigPaths, ConstraintType, PackageEntry};
use crate::package::PackageManager;

/// Pin a package to a specific version
pub fn pin(paths: &ConfigPaths, package: &str, version: Option<&str>, json: bool) -> Result<()> {
    let config_file = &paths.config_file;
    let mut config = load_config(paths)?;

    // If no version specified, use currently installed version
    let pin_version = if let Some(v) = version {
        v.to_string()
    } else {
        let installed_version = get_package_version(package)?;
        if installed_version.is_empty() {
            if json {
                println!(
                    "{}",
                    json!({
                        "success": false,
                        "error": format!("Package '{}' is not installed", package)
                    })
                );
            } else {
                eprintln!(
                    "{} Package '{}' is not installed",
                    "Error:".red().bold(),
                    package
                );
                eprintln!("Specify a version: dcli pin {} <version>", package);
            }
            anyhow::bail!("Package not installed");
        }
        if !json {
            println!(
                "{} Pinning '{}' to currently installed version: {}",
                "→".blue(),
                package,
                installed_version
            );
        }
        installed_version
    };

    // Check if package is already in additional_packages
    let mut found = false;
    for entry in &mut config.additional_packages {
        if entry.name() == package {
            // Update existing entry
            *entry = PackageEntry::WithVersion {
                name: package.to_string(),
                version: Some(pin_version.clone()),
                r#type: None,
            };
            found = true;
            break;
        }
    }

    if !found {
        // Add new entry
        config.additional_packages.push(PackageEntry::WithVersion {
            name: package.to_string(),
            version: Some(pin_version.clone()),
            r#type: None,
        });
    }

    // Save config
    let yaml = serde_yaml::to_string(&config).context("Failed to serialize config")?;
    std::fs::write(config_file, yaml).context("Failed to write config file")?;

    if json {
        println!(
            "{}",
            json!({
                "success": true,
                "message": if found {
                    format!("Updated pin for '{}' to version {}", package, pin_version)
                } else {
                    format!("Pinned '{}' to version {}", package, pin_version)
                },
                "package": package,
                "version": pin_version,
                "action": if found { "updated" } else { "added" }
            })
        );
    } else {
        if found {
            println!(
                "{} Updated pin for '{}' to version {}",
                "✓".green(),
                package,
                pin_version
            );
        } else {
            println!(
                "{} Pinned '{}' to version {}",
                "✓".green(),
                package,
                pin_version
            );
        }
        println!();
        println!("Run 'dcli sync' to apply this version constraint.");
    }

    Ok(())
}

/// Remove version constraint from a package
pub fn unpin(paths: &ConfigPaths, package: &str, json: bool) -> Result<()> {
    let config_file = &paths.config_file;
    let mut config = load_config(paths)?;

    // Find and remove from additional_packages
    let original_len = config.additional_packages.len();
    config
        .additional_packages
        .retain(|entry| entry.name() != package);

    if config.additional_packages.len() == original_len {
        if json {
            println!(
                "{}",
                json!({
                    "success": true,
                    "message": format!("Package '{}' is not in additional_packages", package),
                    "package": package,
                    "action": "none"
                })
            );
        } else {
            println!(
                "{} Package '{}' is not in additional_packages",
                "→".yellow(),
                package
            );
        }
        return Ok(());
    }

    // Save config
    let yaml = serde_yaml::to_string(&config).context("Failed to serialize config")?;
    std::fs::write(config_file, yaml).context("Failed to write config file")?;

    if json {
        println!(
            "{}",
            json!({
                "success": true,
                "message": format!("Removed '{}' from additional_packages", package),
                "package": package,
                "action": "removed"
            })
        );
    } else {
        println!(
            "{} Removed '{}' from additional_packages",
            "✓".green(),
            package
        );
        println!();
        println!("Run 'dcli sync --prune' to remove the package if not needed by other sources.");
    }

    Ok(())
}

/// Generate lockfile with currently installed versions
pub fn lock(paths: &ConfigPaths, json: bool) -> Result<()> {
    if !json {
        println!(
            "{}",
            "Generating lockfile with current package versions...".blue()
        );
    }

    let lockfile = paths.state_dir.join("locked-versions.yaml");

    // Get all installed packages with versions
    let output = Command::new("pacman")
        .args(["-Q"])
        .output()
        .context("Failed to run pacman -Q")?;

    if !output.status.success() {
        anyhow::bail!("pacman -Q failed");
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut packages = Vec::new();

    for line in stdout.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 2 {
            let name = parts[0];
            let version = parts[1];
            let is_rolling = name.ends_with("-git");

            packages.push((name.to_string(), version.to_string(), is_rolling));
        }
    }

    // Generate lockfile
    let timestamp = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ");
    let mut content = format!(
        "# Lockfile generated by dcli lock\n# Generated: {}\n# This file tracks exact installed package versions\n\npackages:\n",
        timestamp
    );

    for (name, version, is_rolling) in &packages {
        content.push_str(&format!("  - name: {}\n", name));
        content.push_str(&format!("    version: \"{}\"\n", version));
        if *is_rolling {
            content.push_str("    rolling: true\n");
        }
    }

    std::fs::create_dir_all(&paths.state_dir).context("Failed to create state directory")?;
    std::fs::write(&lockfile, content).context("Failed to write lockfile")?;

    if json {
        println!(
            "{}",
            json!({
                "success": true,
                "message": format!("Lockfile generated with {} packages", packages.len()),
                "lockfile": lockfile.display().to_string(),
                "package_count": packages.len()
            })
        );
    } else {
        println!("{} Lockfile generated: {}", "✓".green(), lockfile.display());
        println!();
        println!(
            "This lockfile contains {} packages with their exact versions.",
            packages.len()
        );
        println!("Commit this file to track your system's package state.");
    }

    Ok(())
}

/// Show version information for a package
pub fn versions(_paths: &ConfigPaths, package: &str, json: bool) -> Result<()> {
    let installed = get_package_version(package)?;
    let repo_version = get_repo_version(package)?;
    let is_rolling = package.ends_with("-git");
    let cache_versions = get_cache_versions(package)?;

    if json {
        println!(
            "{}",
            json!({
                "package": package,
                "installed": if installed.is_empty() { Value::Null } else { json!(installed) },
                "available": if repo_version.is_empty() { Value::Null } else { json!(repo_version) },
                "rolling": is_rolling,
                "cache_versions": cache_versions
            })
        );
    } else {
        println!(
            "{}",
            format!("Version information for '{}':", package).blue()
        );
        println!();

        if !installed.is_empty() {
            println!("  {}: {}", "Installed".green(), installed);
        } else {
            println!("  {}", "Not installed".yellow());
        }

        if !repo_version.is_empty() {
            println!("  {}: {}", "Available".blue(), repo_version);
        } else {
            println!("  {}", "Not found in repositories".yellow());
        }

        if is_rolling {
            println!();
            println!(
                "  {}: This is a -git package (rolling release)",
                "Note".yellow()
            );
            println!("        Version pinning not recommended for -git packages");
        }

        println!();
        println!("{}", "Versions in local cache:".blue());
        if cache_versions.is_empty() {
            println!("  (none)");
        } else {
            for ver in cache_versions {
                println!("  • {}", ver);
            }
        }
    }

    Ok(())
}

/// Show packages that don't match version constraints
pub fn outdated(paths: &ConfigPaths, json: bool) -> Result<()> {
    if !json {
        println!(
            "{}",
            "Checking for packages with version mismatches...".blue()
        );
        println!();
    }

    let config = load_config(paths)?;
    let pkg_manager = PackageManager::new(paths.clone());
    let declared = pkg_manager.get_declared_packages(&config)?;
    let installed = pkg_manager.get_installed_pacman_packages()?;

    let mut issues = Vec::new();

    for pkg in &declared {
        // Skip if no constraint
        if matches!(pkg.constraint_type, ConstraintType::Latest) || pkg.version.is_none() {
            continue;
        }

        // Only check pacman packages
        if !matches!(pkg.package_type, crate::config::PackageType::Pacman) {
            continue;
        }

        let installed_version = installed.get(&pkg.name);

        if installed_version.is_none() {
            issues.push((
                pkg.name.clone(),
                "not installed".to_string(),
                pkg.version.clone().unwrap_or_default(),
                format!("{:?}", pkg.constraint_type),
            ));
            continue;
        }

        let installed_ver = installed_version.unwrap();
        let target_ver = pkg.version.as_ref().unwrap();

        // Check constraint
        let satisfies = match pkg.constraint_type {
            ConstraintType::Exact => installed_ver == target_ver,
            ConstraintType::Minimum => vercmp(installed_ver, target_ver) >= 0,
            ConstraintType::Maximum => vercmp(installed_ver, target_ver) < 0,
            ConstraintType::Latest => true,
        };

        if !satisfies {
            issues.push((
                pkg.name.clone(),
                installed_ver.clone(),
                target_ver.clone(),
                format!("{:?}", pkg.constraint_type),
            ));
        }
    }

    if json {
        let issues_json: Vec<_> = issues
            .iter()
            .map(|(name, installed, constraint, ctype)| {
                json!({
                    "package": name,
                    "installed": installed,
                    "constraint": constraint,
                    "constraint_type": ctype
                })
            })
            .collect();

        println!(
            "{}",
            json!({
                "has_issues": !issues.is_empty(),
                "issues": issues_json
            })
        );
    } else {
        if issues.is_empty() {
            println!(
                "{} All packages satisfy their version constraints",
                "✓".green()
            );
        } else {
            for (name, installed, constraint, ctype) in issues {
                let op = match ctype.as_str() {
                    "Exact" => "=",
                    "Minimum" => ">=",
                    "Maximum" => "<",
                    _ => "",
                };

                println!(
                    "{} {}: {} (constraint: {}{})",
                    "✗".yellow(),
                    name,
                    installed.yellow(),
                    op,
                    constraint
                );
            }
            println!();
            println!("Run 'dcli sync' to fix version mismatches.");
        }
    }

    Ok(())
}

// Helper functions

fn get_package_version(package: &str) -> Result<String> {
    let output = Command::new("pacman")
        .args(["-Q", package])
        .output()
        .context("Failed to run pacman -Q")?;

    if !output.status.success() {
        return Ok(String::new());
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let parts: Vec<&str> = stdout.trim().split_whitespace().collect();
    if parts.len() >= 2 {
        Ok(parts[1].to_string())
    } else {
        Ok(String::new())
    }
}

fn get_repo_version(package: &str) -> Result<String> {
    let output = Command::new("pacman")
        .args(["-Si", package])
        .output()
        .context("Failed to run pacman -Si")?;

    if !output.status.success() {
        return Ok(String::new());
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    for line in stdout.lines() {
        if line.starts_with("Version") {
            let parts: Vec<&str> = line.split(':').collect();
            if parts.len() >= 2 {
                return Ok(parts[1].trim().to_string());
            }
        }
    }

    Ok(String::new())
}

fn get_cache_versions(package: &str) -> Result<Vec<String>> {
    let cache_dir = std::path::Path::new("/var/cache/pacman/pkg");
    let arch = std::env::consts::ARCH;
    let mut versions = Vec::new();

    if let Ok(entries) = std::fs::read_dir(cache_dir) {
        for entry in entries.flatten() {
            let filename = entry.file_name();
            let filename_str = filename.to_string_lossy();

            if filename_str.starts_with(&format!("{}-", package))
                && filename_str.ends_with(".pkg.tar.zst")
            {
                // Extract version from filename
                // Format: package-version-arch.pkg.tar.zst
                let without_ext = filename_str.trim_end_matches(".pkg.tar.zst");
                let without_arch = without_ext.trim_end_matches(&format!("-{}", arch));
                let without_pkg = without_arch.trim_start_matches(&format!("{}-", package));
                versions.push(without_pkg.to_string());
            }
        }
    }

    Ok(versions)
}

fn vercmp(v1: &str, v2: &str) -> i32 {
    // Use vercmp for proper version comparison
    match Command::new("vercmp").args([v1, v2]).output() {
        Ok(output) => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            stdout.trim().parse().unwrap_or(0)
        }
        Err(_) => {
            // Fallback to simple string comparison if vercmp fails
            if v1 == v2 {
                0
            } else if v1 < v2 {
                -1
            } else {
                1
            }
        }
    }
}
