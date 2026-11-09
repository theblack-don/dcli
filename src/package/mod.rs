use anyhow::{Context, Result};
use colored::Colorize;
use std::collections::{HashMap, HashSet};
use std::process::Command;

use crate::backend::PackageUpdate;
use crate::config::{
    Config, ConfigPaths, FlatpakOptions, PackageEntry, PackageManagerType, PackageType,
};

/// Represents a package with its metadata
#[derive(Debug, Clone)]
pub struct Package {
    pub name: String,
    pub package_type: PackageType,
    /// Extra options for flatpak packages (remote, bundle/ref source, languages)
    pub flatpak: FlatpakOptions,
}

impl From<&PackageEntry> for Package {
    fn from(entry: &PackageEntry) -> Self {
        Self {
            name: entry.name().to_string(),
            package_type: entry.package_type(),
            flatpak: entry.flatpak_options(),
        }
    }
}

/// Build the argument list for `flatpak install` for a package.
///
/// `scope` must be `--user` or `--system`. `default_remote` is used when the
/// package does not specify one and is not a local bundle/ref.
///
/// Note: flatpak has no `--language` option on `install`. Locale extensions are
/// controlled by the `languages` config key; see [`flatpak_configure_languages`].
pub fn flatpak_install_args(
    pkg: &Package,
    scope: &str,
    default_remote: Option<&str>,
) -> Vec<String> {
    let mut args = vec!["install".to_string(), "-y".to_string(), scope.to_string()];

    // A local bundle/ref can come from the explicit `source` field or from
    // the package name itself (e.g. `flatpak:/path/app.flatpak`).
    let source = pkg.flatpak.source.clone().or_else(|| {
        if crate::config::is_flatpak_file(&pkg.name) {
            Some(pkg.name.clone())
        } else {
            None
        }
    });

    if let Some(source) = source {
        if source.to_ascii_lowercase().ends_with(".flatpakref") {
            args.push("--from".to_string());
        } else {
            args.push("--bundle".to_string());
        }
        args.push(source);
    } else {
        let remote = pkg
            .flatpak
            .remote
            .as_deref()
            .or(default_remote)
            .filter(|remote| !remote.is_empty());
        if let Some(remote) = remote {
            args.push(remote.to_string());
        }
        args.push(pkg.name.clone());
    }

    args
}

/// Compute the effective locale languages for a set of flatpak packages.
///
/// Starts with the configured defaults, then adds per-package languages. If
/// any entry is `*` (or `*all*`), the result is just `*`.
pub fn effective_flatpak_languages<'a, I>(packages: I, defaults: &[String]) -> Vec<String>
where
    I: IntoIterator<Item = &'a Package>,
{
    let mut languages: Vec<String> = defaults.to_vec();
    for pkg in packages {
        for lang in &pkg.flatpak.languages {
            if !languages.contains(lang) {
                languages.push(lang.clone());
            }
        }
    }

    if languages
        .iter()
        .any(|lang| lang == "*" || lang.eq_ignore_ascii_case("*all*"))
    {
        return vec!["*".to_string()];
    }

    languages
}

/// Configure the flatpak `languages` key so locale extensions are installed.
///
/// Flatpak reads this key when installing locale extensions. The value is a
/// semicolon-separated list of language codes; `*` installs all languages.
/// Returns `true` when the config was changed.
pub fn flatpak_configure_languages(scope: &str, languages: &[String]) -> Result<bool> {
    if languages.is_empty() {
        return Ok(false);
    }

    let value = languages.join(";");
    // Keep stdout quiet so we never corrupt JSON output from `dcli sync --json`.
    let status = Command::new("flatpak")
        .args(["config", scope, "--set", "languages", &value])
        .stdout(std::process::Stdio::null())
        .status()
        .context("Failed to run flatpak config --set languages")?;

    if !status.success() {
        anyhow::bail!(
            "flatpak config --set languages '{}' failed (exit code: {})",
            value,
            status.code().unwrap_or(-1)
        );
    }

    Ok(true)
}

/// Build the argument list for `flatpak uninstall` for an app ID.
pub fn flatpak_uninstall_args(app_id: &str, scope: &str) -> Vec<String> {
    vec![
        "uninstall".to_string(),
        "-y".to_string(),
        scope.to_string(),
        app_id.to_string(),
    ]
}

/// List Flatpak refs that have updates available.
pub fn check_flatpak_updates(scope: &str) -> Result<Vec<PackageUpdate>> {
    let installed = flatpak_installed_versions(scope).unwrap_or_default();

    let output = Command::new("flatpak")
        .args([
            "remote-ls",
            "--updates",
            "--json",
            "--columns=ref,version,origin",
            scope,
        ])
        .output()
        .context("Failed to run flatpak remote-ls --updates")?;

    if !output.status.success() {
        anyhow::bail!(
            "flatpak remote-ls --updates failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }

    parse_flatpak_updates(&String::from_utf8_lossy(&output.stdout), &installed)
}

fn flatpak_installed_versions(scope: &str) -> Result<HashMap<String, String>> {
    let output = Command::new("flatpak")
        .args(["list", "--json", "--columns=ref,version", scope])
        .output()
        .context("Failed to run flatpak list")?;

    if !output.status.success() {
        return Ok(HashMap::new());
    }

    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).context("Failed to parse flatpak list JSON")?;
    let mut versions = HashMap::new();
    if let Some(entries) = value.as_array() {
        for entry in entries {
            let Some(reference) = entry.get("ref").and_then(|v| v.as_str()) else {
                continue;
            };
            if let Some(version) = entry.get("version").and_then(|v| v.as_str()) {
                versions.insert(normalize_flatpak_ref(reference), version.to_string());
            }
        }
    }
    Ok(versions)
}

fn parse_flatpak_updates(
    text: &str,
    installed: &HashMap<String, String>,
) -> Result<Vec<PackageUpdate>> {
    // `flatpak remote-ls --updates --json` prints nothing (instead of `[]`)
    // when there are no updates.
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }

    let value: serde_json::Value =
        serde_json::from_str(text).context("Failed to parse flatpak remote-ls JSON")?;
    if value.is_null() {
        return Ok(Vec::new());
    }
    let entries = value
        .as_array()
        .context("Unexpected flatpak remote-ls JSON shape")?;

    let mut updates = Vec::new();
    let mut seen = HashSet::new();
    for entry in entries {
        let Some(reference) = entry.get("ref").and_then(|v| v.as_str()) else {
            continue;
        };
        let normalized = normalize_flatpak_ref(reference);
        if !seen.insert(normalized.clone()) {
            continue;
        }
        let name = flatpak_ref_name(reference);
        let available = entry
            .get("version")
            .and_then(|v| v.as_str())
            .map(|v| v.to_string());
        updates.push(PackageUpdate {
            name,
            current: installed.get(&normalized).cloned(),
            available,
        });
    }

    Ok(updates)
}

/// Flatpak `list` refs omit the `app/`/`runtime/` prefix; normalize both forms
/// so installed and remote refs can be compared.
fn normalize_flatpak_ref(reference: &str) -> String {
    let parts: Vec<&str> = reference.split('/').collect();
    if parts.len() >= 2 && matches!(parts[0], "app" | "runtime") {
        parts[1..].join("/")
    } else {
        reference.to_string()
    }
}

fn flatpak_ref_name(reference: &str) -> String {
    let parts: Vec<&str> = reference.split('/').collect();
    if parts.len() >= 2 && matches!(parts[0], "app" | "runtime") {
        parts[1].to_string()
    } else {
        parts
            .first()
            .copied()
            .unwrap_or(reference)
            .to_string()
    }
}

#[cfg(test)]
mod update_tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn parses_flatpak_update_json() {
        let mut installed = HashMap::new();
        installed.insert("com.spotify.Client/x86_64/stable".to_string(), "1.2.3".to_string());
        let updates = parse_flatpak_updates(
            r#"[{"ref":"app/com.spotify.Client/x86_64/stable","version":"1.2.4","origin":"flathub"}]"#,
            &installed,
        )
        .unwrap();
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].name, "com.spotify.Client");
        assert_eq!(updates[0].current.as_deref(), Some("1.2.3"));
        assert_eq!(updates[0].available.as_deref(), Some("1.2.4"));
    }

    #[test]
    fn treats_empty_flatpak_output_as_no_updates() {
        let updates = parse_flatpak_updates("", &HashMap::new()).unwrap();
        assert!(updates.is_empty());
    }
}

/// Whether a flatpak package is installed.
///
/// Bare bundle/`.flatpakref` paths cannot be matched against installed app IDs,
/// so they are always considered not installed (installing is idempotent).
pub fn flatpak_is_installed(pkg: &Package, installed: &HashSet<String>) -> bool {
    if crate::config::is_flatpak_file(&pkg.name) {
        false
    } else {
        installed.contains(&pkg.name)
    }
}

/// Locate a module by name in the modules directory.
///
/// Supports legacy single-file modules (.yaml/.lua/.nix) and directory-based
/// modules containing module.yaml, module.lua, or module.nix.
pub fn find_module_path(modules_dir: &std::path::Path, module_name: &str) -> Option<std::path::PathBuf> {
    let module_dir = modules_dir.join(module_name);

    if module_dir.exists()
        && (module_dir.join("module.yaml").exists()
            || module_dir.join("module.lua").exists()
            || module_dir.join("module.nix").exists())
    {
        return Some(module_dir);
    }

    for ext in ["yaml", "lua", "nix"] {
        let candidate = modules_dir.join(format!("{}.{}", module_name, ext));
        if candidate.exists() {
            return Some(candidate);
        }
    }

    None
}

/// Package manager for handling all package operations
pub struct PackageManager {
    paths: ConfigPaths,
}

impl PackageManager {
    pub fn new(paths: ConfigPaths) -> Self {
        Self { paths }
    }

    /// Get all declared packages from base, system-packages, declared-packages, host, modules, and additional packages
    pub fn get_declared_packages(&self, config: &Config) -> Result<Vec<Package>> {
        let mut packages = Vec::new();
        let mut excluded = HashSet::new();

        // 1. Load base packages (includes nix_packages)
        let base_file = self.paths.base_packages_file();
        if base_file.exists() {
            let base_list = crate::config::load_package_list_any(&base_file)?;
            for entry in base_list.all_packages() {
                packages.push(Package::from(&entry));
            }
        }

        // 2. Load declared-packages (created by dcli install/search, includes nix_packages)
        let (preferred_declared, fallback_declared) =
            crate::config::declared_packages_paths(&self.paths)?;
        let declared_packages_file = if preferred_declared.exists() {
            preferred_declared
        } else if fallback_declared.exists() {
            fallback_declared
        } else {
            preferred_declared
        };
        if declared_packages_file.exists() {
            let declared_list = crate::config::load_package_list_any(&declared_packages_file)?;
            for entry in declared_list.all_packages() {
                packages.push(Package::from(&entry));
            }
        }

        // 3. Load system-packages-{host}.yaml (created by dcli merge, includes nix_packages)
        let system_packages_file = self
            .paths
            .config_dir
            .join(format!("system-packages-{}.yaml", config.host));
        if system_packages_file.exists() {
            let system_list = crate::config::load_package_list_any(&system_packages_file)?;
            for entry in system_list.all_packages() {
                packages.push(Package::from(&entry));
            }
        }

        // 4. Load host-specific packages and exclusions from resolved config
        for entry in &config.packages {
            packages.push(Package::from(entry));
        }
        excluded.extend(config.exclude.iter().cloned());

        // 5. Load enabled module packages (supports legacy yaml, lua, and directory modules)
        for module_name in &config.enabled_modules {
            let module_path = match find_module_path(&self.paths.modules_dir(), module_name) {
                Some(path) => path,
                None => {
                    log::warn!("Module '{}' not found", module_name);
                    continue;
                }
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

        // 6. Load additional packages from config (backwards compatibility)
        for entry in &config.additional_packages {
            packages.push(Package::from(entry));
        }

        // Remove duplicates and excluded packages
        let mut unique_packages: HashMap<String, Package> = HashMap::new();

        for pkg in packages {
            if excluded.contains(&pkg.name) {
                continue;
            }

            // Simply use the last occurrence (allows later definitions to override earlier ones)
            unique_packages.insert(pkg.name.clone(), pkg);
        }

        Ok(unique_packages.into_values().collect())
    }

    /// Get all declared COPR repositories from base, system-packages,
    /// declared-packages, the host config, and enabled modules.
    ///
    /// Repositories are deduplicated while preserving declaration order.
    pub fn get_declared_copr_repos(&self, config: &Config) -> Result<Vec<String>> {
        let mut repos = Vec::new();
        let mut seen = HashSet::new();

        {
            let mut add = |repo: String| {
                if !repo.is_empty() && seen.insert(repo.clone()) {
                    repos.push(repo);
                }
            };

            // 1. Base packages
            let base_file = self.paths.base_packages_file();
            if base_file.exists() {
                let base_list = crate::config::load_package_list_any(&base_file)?;
                for repo in base_list.copr_repos {
                    add(repo);
                }
            }

            // 2. declared-packages
            let (preferred_declared, fallback_declared) =
                crate::config::declared_packages_paths(&self.paths)?;
            let declared_packages_file = if preferred_declared.exists() {
                preferred_declared
            } else if fallback_declared.exists() {
                fallback_declared
            } else {
                preferred_declared
            };
            if declared_packages_file.exists() {
                let declared_list =
                    crate::config::load_package_list_any(&declared_packages_file)?;
                for repo in declared_list.copr_repos {
                    add(repo);
                }
            }

            // 3. system-packages-{host}
            let system_packages_file = self
                .paths
                .config_dir
                .join(format!("system-packages-{}.yaml", config.host));
            if system_packages_file.exists() {
                let system_list = crate::config::load_package_list_any(&system_packages_file)?;
                for repo in system_list.copr_repos {
                    add(repo);
                }
            }

            // 4. Host config
            for repo in &config.copr_repos {
                add(repo.clone());
            }

            // 5. Enabled modules
            for module_name in &config.enabled_modules {
                let module_path = match find_module_path(&self.paths.modules_dir(), module_name) {
                    Some(path) => path,
                    None => {
                        log::warn!("Module '{}' not found", module_name);
                        continue;
                    }
                };

                match crate::config::load_module(&module_path) {
                    Ok(module) => {
                        for repo in module.copr_repos() {
                            add(repo);
                        }
                    }
                    Err(e) => {
                        log::warn!("Failed to load module '{}': {}", module_name, e);
                    }
                }
            }
        }

        Ok(repos)
    }

    /// Enable all declared COPR repositories before installing native
    /// packages. This is a no-op on non-dnf systems.
    pub fn enable_declared_copr_repos(&self, config: &Config, json: bool) -> Result<()> {
        let repos = self.get_declared_copr_repos(config)?;
        if repos.is_empty() {
            return Ok(());
        }

        if crate::config::resolve_package_manager(config)? != PackageManagerType::Dnf {
            log::debug!("COPR repositories are only supported on dnf systems");
            return Ok(());
        }

        if !json {
            println!();
            println!("{}", "Enabling COPR repositories...".blue());
        }

        let backend = crate::backend::create_backend(config)?;
        let repo_refs: Vec<&str> = repos.iter().map(|s| s.as_str()).collect();
        backend.enable_copr_repos(&repo_refs)?;

        if !json {
            println!(
                "{}",
                format!(
                    "✓ Enabled {} COPR repositor{}",
                    repos.len(),
                    if repos.len() == 1 { "y" } else { "ies" }
                )
                .green()
            );
        }

        Ok(())
    }

    /// Get installed native packages with versions (uses the configured backend)
    pub fn get_installed_native_packages(
        &self,
        config: &Config,
    ) -> Result<HashMap<String, String>> {
        let backend = crate::backend::create_backend(config)?;
        backend.get_installed_packages()
    }

    /// Get installed native packages with versions (legacy name, uses pacman directly)
    /// Prefer get_installed_native_packages() for new code
    pub fn get_installed_pacman_packages(&self) -> Result<HashMap<String, String>> {
        let output = std::process::Command::new("pacman")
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
            .args(["list", "--app", "--columns=application", scope])
            .output();

        match output {
            Ok(output) if output.status.success() => {
                let stdout = String::from_utf8_lossy(&output.stdout);
                Ok(stdout.lines().map(|s| s.to_string()).collect())
            }
            _ => Ok(Vec::new()), // Flatpak not installed or no packages
        }
    }

    /// Check if a package needs to be installed
    #[allow(dead_code)]
    pub fn check_package_status(
        &self,
        pkg: &Package,
        installed: &HashMap<String, String>,
    ) -> PackageStatus {
        match &pkg.package_type {
            PackageType::Native => {
                if installed.contains_key(&pkg.name) {
                    PackageStatus::Satisfied
                } else {
                    PackageStatus::NeedsInstall
                }
            }
            PackageType::Flatpak => PackageStatus::NeedsInstall,
            PackageType::Deb => PackageStatus::NeedsInstall,
            PackageType::Nix => PackageStatus::NeedsInstall,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub enum PackageStatus {
    Satisfied,
    NeedsInstall,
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
    pub to_remove: Vec<String>,
    pub flatpak_to_install: Vec<Package>,
    pub flatpak_to_remove: Vec<String>,
}

impl SyncPlan {
    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.to_install.is_empty()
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

    fn flatpak_pkg(name: &str, flatpak: FlatpakOptions) -> Package {
        Package {
            name: name.to_string(),
            package_type: PackageType::Flatpak,
            flatpak,
        }
    }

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

    #[test]
    fn test_flatpak_install_args_default_remote() {
        let pkg = flatpak_pkg("org.videolan.VLC", FlatpakOptions::default());
        let args = flatpak_install_args(&pkg, "--user", Some("flathub"));
        assert_eq!(
            args,
            vec!["install", "-y", "--user", "flathub", "org.videolan.VLC"]
        );
    }

    #[test]
    fn test_flatpak_install_args_no_remote() {
        let pkg = flatpak_pkg("org.videolan.VLC", FlatpakOptions::default());
        let args = flatpak_install_args(&pkg, "--system", None);
        assert_eq!(args, vec!["install", "-y", "--system", "org.videolan.VLC"]);
    }

    #[test]
    fn test_flatpak_install_args_package_remote_overrides_default() {
        let pkg = flatpak_pkg(
            "org.videolan.VLC",
            FlatpakOptions {
                remote: Some("myrepo".to_string()),
                ..FlatpakOptions::default()
            },
        );
        let args = flatpak_install_args(&pkg, "--user", Some("flathub"));
        assert_eq!(
            args,
            vec!["install", "-y", "--user", "myrepo", "org.videolan.VLC"]
        );
    }

    #[test]
    fn test_flatpak_install_args_bundle_source() {
        let pkg = flatpak_pkg(
            "org.videolan.VLC",
            FlatpakOptions {
                source: Some("/tmp/VLC.flatpak".to_string()),
                ..FlatpakOptions::default()
            },
        );
        let args = flatpak_install_args(&pkg, "--user", Some("flathub"));
        assert_eq!(
            args,
            vec!["install", "-y", "--user", "--bundle", "/tmp/VLC.flatpak"]
        );
    }

    #[test]
    fn test_flatpak_install_args_bare_ref_file() {
        let pkg = flatpak_pkg("/tmp/VLC.flatpakref", FlatpakOptions::default());
        let args = flatpak_install_args(&pkg, "--user", Some("flathub"));
        assert_eq!(
            args,
            vec!["install", "-y", "--user", "--from", "/tmp/VLC.flatpakref"]
        );
    }

    #[test]
    fn test_effective_flatpak_languages() {
        let defaults = vec!["en".to_string()];
        let pkg = flatpak_pkg(
            "a",
            FlatpakOptions {
                languages: vec!["de".to_string()],
                ..FlatpakOptions::default()
            },
        );
        let all = flatpak_pkg(
            "b",
            FlatpakOptions {
                languages: vec!["*".to_string()],
                ..FlatpakOptions::default()
            },
        );

        assert_eq!(
            effective_flatpak_languages([&pkg], &defaults),
            vec!["en", "de"]
        );
        assert_eq!(
            effective_flatpak_languages([&pkg, &all], &defaults),
            vec!["*"]
        );
    }
}
