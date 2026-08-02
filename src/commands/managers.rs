use anyhow::Result;
use colored::*;
use serde::Serialize;

use crate::config::{
    load_config, resolve_enabled_managers, resolve_package_manager, ConfigPaths, ManagerName,
    PackageManagerType,
};

#[derive(Serialize)]
struct ManagersOutput {
    native_manager: NativeManagerInfo,
    enabled_managers: Vec<ManagerInfo>,
    package_counts: ManagerPackageCounts,
}

#[derive(Serialize)]
struct NativeManagerInfo {
    name: String,
    #[serde(rename = "type")]
    pm_type: String,
    detected: bool,
}

#[derive(Serialize)]
struct ManagerInfo {
    name: String,
    is_native: bool,
    is_overlay: bool,
    binary_available: bool,
    package_count: usize,
}

#[derive(Serialize)]
struct ManagerPackageCounts {
    universal: usize,
    arch: usize,
    debian: usize,
    fedora: usize,
    flatpak: usize,
    nix: usize,
    rpm: usize,
}

pub fn run(paths: &ConfigPaths, json: bool) -> Result<()> {
    let config = load_config(paths)?;
    let native_pm = resolve_package_manager(&config)?;
    let enabled = resolve_enabled_managers(&config)?;

    let counts = ManagerPackageCounts {
        universal: config.packages.len() + config.additional_packages.len(),
        arch: config.packages_arch.len(),
        debian: config.packages_debian.len(),
        fedora: config.packages_fedora.len(),
        flatpak: config.packages_flatpak.len(),
        nix: config.packages_nix.len(),
        rpm: config.packages_rpm.len(),
    };

    if json {
        let mut manager_infos = Vec::new();
        for mgr in &enabled {
            let pkg_count = match mgr {
                ManagerName::Arch => counts.arch,
                ManagerName::Debian => counts.debian,
                ManagerName::Fedora => counts.fedora,
                ManagerName::Flatpak => counts.flatpak,
                ManagerName::Nix => counts.nix,
                ManagerName::Rpm => counts.rpm,
            };
            manager_infos.push(ManagerInfo {
                name: mgr.display_name().to_string(),
                is_native: mgr.is_native(),
                is_overlay: mgr.is_overlay(),
                binary_available: mgr.binary_available(),
                package_count: pkg_count,
            });
        }

        let output = ManagersOutput {
            native_manager: NativeManagerInfo {
                name: ManagerName::from_package_manager_type(&native_pm)
                    .display_name()
                    .to_string(),
                pm_type: format!("{:?}", native_pm).to_lowercase(),
                detected: true,
            },
            enabled_managers: manager_infos,
            package_counts: counts,
        };
        println!("{}", serde_json::to_string_pretty(&output)?);
    } else {
        println!("{}", "=== dcli Package Managers ===".blue().bold());
        println!();

        // Native manager
        let native_name = ManagerName::from_package_manager_type(&native_pm);
        println!("{}", "Native package manager:".cyan().bold());
        println!(
            "  {} {} {}",
            "✓".green(),
            native_name.display_name().green().bold(),
            "(always active)".dimmed()
        );
        println!(
            "    Universal packages (packages): {}",
            counts.universal.to_string().green()
        );

        // Show native distro-specific count
        let native_distro_count = match native_pm {
            PackageManagerType::Pacman => counts.arch,
            PackageManagerType::Apt => counts.debian,
            PackageManagerType::Dnf => counts.fedora,
        };
        let native_distro_field = match native_pm {
            PackageManagerType::Pacman => "packages_arch",
            PackageManagerType::Apt => "packages_debian",
            PackageManagerType::Dnf => "packages_fedora",
        };
        if native_distro_count > 0 {
            println!(
                "    Distro-specific ({}): {}",
                native_distro_field,
                native_distro_count.to_string().green()
            );
        }
        println!();

        // Additional native-type managers (e.g. apt/dnf enabled alongside pacman)
        let additional: Vec<&ManagerName> = enabled
            .iter()
            .filter(|m| m.is_native() && *m != &native_name)
            .collect();
        if !additional.is_empty() {
            println!("{}", "Additional native-type managers:".cyan().bold());
            for mgr in &additional {
                let available = mgr.binary_available();
                let status = if available {
                    "✓".green()
                } else {
                    "✗".red()
                };
                let pkg_count = match mgr {
                    ManagerName::Debian => counts.debian,
                    ManagerName::Fedora => counts.fedora,
                    _ => 0,
                };
                let field_name = match mgr {
                    ManagerName::Debian => "packages_debian",
                    ManagerName::Fedora => "packages_fedora",
                    _ => "",
                };
                println!("  {} {}", status, mgr.display_name().blue());
                if !available {
                    println!("    {}", "Binary not found on system".red());
                }
                if pkg_count > 0 {
                    println!(
                        "    Packages ({}): {}",
                        field_name,
                        pkg_count.to_string().green()
                    );
                }
            }
            println!();
        }

        // Overlay / secondary managers
        let overlays: Vec<&ManagerName> = enabled.iter().filter(|m| m.is_overlay()).collect();
        if overlays.is_empty() {
            println!("{}", "Overlay managers: None".yellow());
        } else {
            println!("{}", "Overlay managers:".cyan().bold());
            for mgr in &overlays {
                let available = mgr.binary_available();
                let status = if available {
                    "✓".green()
                } else {
                    "✗".red()
                };
                let pkg_count = match mgr {
                    ManagerName::Flatpak => counts.flatpak,
                    ManagerName::Nix => counts.nix,
                    ManagerName::Rpm => counts.rpm,
                    _ => 0,
                };
                let field_name = match mgr {
                    ManagerName::Flatpak => "packages_flatpak",
                    ManagerName::Nix => "packages_nix",
                    ManagerName::Rpm => "packages_rpm",
                    _ => "",
                };
                println!("  {} {}", status, mgr.display_name().blue());
                if !available {
                    println!("    {}", "Binary not found on system".red());
                }
                if pkg_count > 0 {
                    println!(
                        "    Packages ({}): {}",
                        field_name,
                        pkg_count.to_string().green()
                    );
                }
            }
        }
        println!();

        // Show inactive distro-specific lists (informational)
        let inactive_distro_lists: Vec<(&str, usize)> = [
            ("packages_arch", counts.arch, PackageManagerType::Pacman),
            ("packages_debian", counts.debian, PackageManagerType::Apt),
            ("packages_fedora", counts.fedora, PackageManagerType::Dnf),
        ]
        .iter()
        .filter(|(_, count, pm)| *count > 0 && *pm != native_pm)
        .map(|(name, count, _)| (*name, *count))
        .collect();

        if !inactive_distro_lists.is_empty() {
            println!("{}", "Inactive distro-specific lists:".yellow().bold());
            for (name, count) in &inactive_distro_lists {
                println!(
                    "  {} {} ({} packages, not used on this system)",
                    "○".dimmed(),
                    name.dimmed(),
                    count
                );
            }
            println!();
        }

        // Show enabled_managers config
        if config.enabled_managers.is_empty() {
            println!(
                "{} {} {}",
                "ℹ".blue(),
                "enabled_managers:".dimmed(),
                "(not set — auto-detecting)".dimmed()
            );
        } else {
            println!(
                "{} {}: [{}]",
                "ℹ".blue(),
                "enabled_managers".dimmed(),
                config.enabled_managers.join(", ").dimmed()
            );
        }
    }

    Ok(())
}
