pub mod apt;
pub mod dnf;
pub mod pacman;

use anyhow::Result;
use serde::Serialize;
use std::collections::HashMap;

use crate::config::{Config, PackageManagerType};

/// A package with an update available from a package source.
#[derive(Debug, Clone, Serialize)]
pub struct PackageUpdate {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub available: Option<String>,
}

/// Trait abstracting native package manager operations.
/// Flatpak operations are handled separately (same on all distros).
#[allow(dead_code)]
pub trait PkgBackend {
    /// Install packages non-interactively (batch mode, used by sync)
    fn install_packages_batch(&self, packages: &[&str]) -> Result<bool>;

    /// Install a single package interactively (used by `dcli install`)
    fn install_interactive(&self, package: &str) -> Result<bool>;

    /// Remove packages non-interactively (batch mode, used by sync prune)
    fn remove_packages_batch(&self, packages: &[&str]) -> Result<bool>;

    /// Remove a single package interactively (used by `dcli remove`)
    fn remove_interactive(&self, package: &str) -> Result<bool>;

    /// Refresh the package database
    fn refresh_db(&self) -> Result<()>;

    /// Enable COPR repositories before installing native packages.
    /// Only dnf-based backends support this; others ignore it so shared
    /// configurations remain portable.
    fn enable_copr_repos(&self, _repos: &[&str]) -> Result<()> {
        Ok(())
    }

    /// Full system update (interactive)
    fn system_update(&self, devel: bool) -> Result<bool>;

    /// List packages with updates available, without installing anything.
    fn check_updates(&self) -> Result<Vec<PackageUpdate>>;

    /// Get all installed packages with their versions
    fn get_installed_packages(&self) -> Result<HashMap<String, String>>;

    /// Get explicitly installed package names (not dependencies)
    fn get_explicit_packages(&self) -> Result<Vec<String>>;

    /// Get all installed package names (including dependencies)
    /// Default implementation falls back to get_explicit_packages
    fn get_all_packages(&self) -> Result<Vec<String>> {
        self.get_explicit_packages()
    }

    /// Check if a single package is installed
    fn is_installed(&self, package: &str) -> bool;

    /// Get the installed version of a package
    fn get_package_version(&self, package: &str) -> Result<Option<String>>;

    /// Check if a package is available in repos
    fn is_available(&self, package: &str) -> bool;

    /// Check package info (for validation)
    fn check_package_exists(&self, package: &str) -> bool;

    /// List all available packages (for search/fzf)
    fn list_available_packages(&self) -> Result<Vec<String>>;

    /// Get the package info command for fzf preview
    fn package_info_command(&self) -> &str;

    /// Compare two version strings. Returns -1, 0, or 1.
    fn compare_versions(&self, v1: &str, v2: &str) -> i32;

    /// Human-readable name for this backend (for log messages)
    fn name(&self) -> &str;

    /// Install local .deb packages (only supported on apt-based systems)
    /// Default implementation returns an error for non-apt backends
    fn install_deb_packages(&self, _deb_paths: &[&str]) -> Result<bool> {
        anyhow::bail!("Installing .deb packages is only supported on apt-based systems")
    }
}

/// Create a PkgBackend instance based on the resolved package manager type.
pub fn create_backend(config: &Config) -> Result<Box<dyn PkgBackend>> {
    let pm_type = crate::config::resolve_package_manager(config)?;

    match pm_type {
        PackageManagerType::Pacman => {
            let aur_helper = crate::config::resolve_aur_helper(config)?;
            Ok(Box::new(pacman::PacmanBackend::new(aur_helper)))
        }
        PackageManagerType::Apt => Ok(Box::new(apt::AptBackend::new())),
        PackageManagerType::Dnf => Ok(Box::new(dnf::DnfBackend::new())),
    }
}
