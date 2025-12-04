use anyhow::{Context, Result};
use std::collections::{HashMap, HashSet};
use std::process::Command;

use crate::config::{Config, ConfigPaths, ConstraintType, PackageEntry, PackageType};

/// Represents a package with its metadata and version constraints
#[derive(Debug, Clone)]
pub struct Package {
    pub name: String,
    pub version: Option<String>,
    pub constraint_type: ConstraintType,
    pub package_type: PackageType,
}

impl From<&PackageEntry> for Package {
    fn from(entry: &PackageEntry) -> Self {
        Self {
            name: entry.name().to_string(),
            version: entry.version_stripped(),
            constraint_type: entry.constraint_type(),
            package_type: entry.package_type(),
        }
    }
}

/// Package manager for handling all package operations
pub struct PackageManager {
    paths: ConfigPaths,
}

impl PackageManager {
    pub fn new(paths: ConfigPaths) -> Self {
        Self { paths }
    }

    /// Get all declared packages from base, host, modules, and additional packages
    pub fn get_declared_packages(&self, config: &Config) -> Result<Vec<Package>> {
        let mut packages = Vec::new();
        let mut excluded = HashSet::new();

        // 1. Load base packages
        let base_file = self.paths.base_packages_file();
        if base_file.exists() {
            let base_list = crate::config::load_package_list(&base_file)?;
            for entry in &base_list.packages {
                packages.push(Package::from(entry));
            }
        }

        // 2. Load host-specific packages and exclusions
        let host_file = self.paths.host_packages_file(&config.host);
        if host_file.exists() {
            let host_list = crate::config::load_package_list(&host_file)?;
            for entry in &host_list.packages {
                packages.push(Package::from(entry));
            }
            excluded.extend(host_list.exclude.iter().cloned());
        }

        // 3. Load enabled module packages (supports both legacy and directory modules)
        for module_name in &config.enabled_modules {
            // Try to find module as either file or directory
            let modules_dir = self.paths.modules_dir();
            let module_file = modules_dir.join(format!("{}.yaml", module_name));
            let module_dir = modules_dir.join(module_name);

            let module_path = if module_dir.exists() && module_dir.join("module.yaml").exists() {
                module_dir
            } else if module_file.exists() {
                module_file
            } else {
                log::warn!("Module '{}' not found", module_name);
                continue;
            };

            match crate::config::load_module(&module_path) {
                Ok(module) => {
                    for entry in module.packages() {
                        packages.push(Package::from(&entry));
                    }
                }
                Err(e) => {
                    log::warn!("Failed to load module '{}': {}", module_name, e);
                }
            }
        }

        // 4. Load additional packages from config
        for entry in &config.additional_packages {
            packages.push(Package::from(entry));
        }

        // Remove duplicates and excluded packages
        // When duplicates exist, prefer the one with the most specific version constraint
        let mut unique_packages: HashMap<String, Package> = HashMap::new();

        for pkg in packages {
            if excluded.contains(&pkg.name) {
                continue;
            }

            if let Some(existing) = unique_packages.get(&pkg.name) {
                // If this package has a more specific constraint, replace the existing one
                let replace = match (&existing.constraint_type, &pkg.constraint_type) {
                    // Latest is least specific, always replace it
                    (ConstraintType::Latest, _) => true,
                    // Minimum is more specific than Latest, but less than Exact/Maximum
                    (ConstraintType::Minimum, ConstraintType::Exact | ConstraintType::Maximum) => {
                        true
                    }
                    // If both are the same constraint type, prefer the one with a version
                    (_, _) if existing.version.is_none() && pkg.version.is_some() => true,
                    // Otherwise keep the existing one
                    _ => false,
                };

                if replace {
                    unique_packages.insert(pkg.name.clone(), pkg);
                }
            } else {
                unique_packages.insert(pkg.name.clone(), pkg);
            }
        }

        Ok(unique_packages.into_values().collect())
    }

    /// Get installed pacman packages with versions
    pub fn get_installed_pacman_packages(&self) -> Result<HashMap<String, String>> {
        let output = Command::new("pacman")
            .args(["-Q"])
            .output()
            .context("Failed to run pacman -Q")?;

        if !output.status.success() {
            anyhow::bail!("pacman -Q failed");
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut packages = HashMap::new();

        for line in stdout.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() == 2 {
                packages.insert(parts[0].to_string(), parts[1].to_string());
            }
        }

        Ok(packages)
    }

    /// Get installed flatpak packages
    pub fn get_installed_flatpaks(&self, scope: &str) -> Result<Vec<String>> {
        let output = Command::new("flatpak")
            .args(["list", "--columns=application", scope])
            .output();

        match output {
            Ok(output) if output.status.success() => {
                let stdout = String::from_utf8_lossy(&output.stdout);
                Ok(stdout.lines().map(|s| s.to_string()).collect())
            }
            _ => Ok(Vec::new()), // Flatpak not installed or no packages
        }
    }

    /// Check if a package needs to be installed or updated
    #[allow(dead_code)]
    pub fn check_package_status(
        &self,
        pkg: &Package,
        installed: &HashMap<String, String>,
    ) -> PackageStatus {
        match &pkg.package_type {
            PackageType::Pacman => {
                if let Some(installed_ver) = installed.get(&pkg.name) {
                    if let Some(required_ver) = &pkg.version {
                        match pkg.constraint_type {
                            ConstraintType::Latest => PackageStatus::Satisfied,
                            ConstraintType::Exact => {
                                if installed_ver == required_ver {
                                    PackageStatus::Satisfied
                                } else {
                                    let cmp = compare_versions(installed_ver, required_ver);
                                    if cmp > 0 {
                                        PackageStatus::NeedsDowngrade {
                                            current: installed_ver.clone(),
                                            target: required_ver.clone(),
                                        }
                                    } else {
                                        PackageStatus::NeedsUpgrade {
                                            target: required_ver.clone(),
                                        }
                                    }
                                }
                            }
                            ConstraintType::Minimum => {
                                if compare_versions(installed_ver, required_ver) < 0 {
                                    PackageStatus::NeedsUpgrade {
                                        target: required_ver.clone(),
                                    }
                                } else {
                                    PackageStatus::Satisfied
                                }
                            }
                            ConstraintType::Maximum => {
                                if compare_versions(installed_ver, required_ver) >= 0 {
                                    PackageStatus::NeedsDowngrade {
                                        current: installed_ver.clone(),
                                        target: required_ver.clone(),
                                    }
                                } else {
                                    PackageStatus::Satisfied
                                }
                            }
                        }
                    } else {
                        PackageStatus::Satisfied
                    }
                } else {
                    PackageStatus::NeedsInstall
                }
            }
            PackageType::Flatpak => PackageStatus::NeedsInstall, // Simplified for now
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub enum PackageStatus {
    Satisfied,
    NeedsInstall,
    NeedsUpgrade { target: String },
    NeedsDowngrade { current: String, target: String },
}

/// Compare two version strings (simple implementation)
/// Returns: -1 if v1 < v2, 0 if v1 == v2, 1 if v1 > v2
#[allow(dead_code)]
pub fn compare_versions(v1: &str, v2: &str) -> i32 {
    // Use vercmp from pacman if available, otherwise do simple comparison
    let output = Command::new("vercmp").args([v1, v2]).output();

    match output {
        Ok(output) if output.status.success() => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            stdout.trim().parse().unwrap_or(0)
        }
        _ => {
            // Fallback: simple string comparison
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

/// Represents the sync plan (what needs to be done)
#[derive(Debug, Default)]
#[allow(dead_code)]
pub struct SyncPlan {
    pub to_install: Vec<Package>,
    pub to_upgrade: Vec<Package>,
    pub to_downgrade: Vec<(Package, String)>, // (package, current_version)
    pub to_remove: Vec<String>,
    pub flatpak_to_install: Vec<String>,
    pub flatpak_to_remove: Vec<String>,
}

impl SyncPlan {
    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.to_install.is_empty()
            && self.to_upgrade.is_empty()
            && self.to_downgrade.is_empty()
            && self.to_remove.is_empty()
            && self.flatpak_to_install.is_empty()
            && self.flatpak_to_remove.is_empty()
    }

    #[allow(dead_code)]
    pub fn summary(&self) -> String {
        let mut lines = Vec::new();

        if !self.to_install.is_empty() {
            lines.push(format!("Packages to install: {}", self.to_install.len()));
        }
        if !self.to_upgrade.is_empty() {
            lines.push(format!("Packages to upgrade: {}", self.to_upgrade.len()));
        }
        if !self.to_downgrade.is_empty() {
            lines.push(format!(
                "Packages to downgrade: {}",
                self.to_downgrade.len()
            ));
        }
        if !self.flatpak_to_install.is_empty() {
            lines.push(format!(
                "Flatpaks to install: {}",
                self.flatpak_to_install.len()
            ));
        }

        if lines.is_empty() {
            "No changes needed".to_string()
        } else {
            lines.join("\n")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compare_versions() {
        // Note: This will fallback to string comparison if vercmp not available
        assert_eq!(compare_versions("1.0.0", "1.0.0"), 0);
    }

    #[test]
    fn test_sync_plan_empty() {
        let plan = SyncPlan::default();
        assert!(plan.is_empty());
    }
}
