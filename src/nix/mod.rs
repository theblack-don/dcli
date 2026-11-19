use anyhow::{Context, Result};
use colored::*;
use std::collections::{BTreeMap, HashSet};
use std::io::{self, Write};
use std::path::Path;
use std::process::Command;

use crate::config::{
    Config, ConfigPaths, NixFlakeInput, NixGuiPackage, PackageManagerType, PackageType,
};

pub mod nixos;

/// Check if nix is installed
pub fn is_nix_installed() -> bool {
    which::which("nix").is_ok() || nix_binary_path().is_some()
}

/// Check if home-manager is installed
pub fn is_home_manager_installed() -> bool {
    which::which("home-manager").is_ok() || home_manager_binary_path().is_some()
}

fn home_dir() -> Option<std::path::PathBuf> {
    std::env::var("HOME").ok().map(std::path::PathBuf::from)
}

/// Resolve the path to the nix binary, checking common installation paths
fn nix_binary_path() -> Option<std::path::PathBuf> {
    let home = home_dir()?;
    let candidates = [
        home.join(".nix-profile/bin/nix"),
        std::path::PathBuf::from("/nix/var/nix/profiles/default/bin/nix"),
    ];
    candidates.into_iter().find(|p| p.exists())
}

/// Resolve the path to the home-manager binary, checking common installation paths
fn home_manager_binary_path() -> Option<std::path::PathBuf> {
    let home = home_dir()?;
    let candidates = [
        home.join(".nix-profile/bin/home-manager"),
    ];
    candidates.into_iter().find(|p| p.exists())
}

/// Get the home-manager command (PATH or fallback path)
fn home_manager_command() -> String {
    which::which("home-manager")
        .ok()
        .map(|p| p.to_string_lossy().to_string())
        .or_else(|| home_manager_binary_path().map(|p| p.to_string_lossy().to_string()))
        .unwrap_or_else(|| "home-manager".to_string())
}

/// Get the nix command (PATH or fallback path)
pub fn nix_command() -> String {
    which::which("nix")
        .ok()
        .map(|p| p.to_string_lossy().to_string())
        .or_else(|| nix_binary_path().map(|p| p.to_string_lossy().to_string()))
        .unwrap_or_else(|| "nix".to_string())
}

/// Check if nix-daemon systemd service is active
pub fn is_nix_daemon_running() -> bool {
    Command::new("systemctl")
        .args(["is-active", "nix-daemon"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Start the nix-daemon via systemctl
pub fn start_nix_daemon() -> Result<()> {
    let status = Command::new("sudo")
        .args(["systemctl", "start", "nix-daemon"])
        .stdin(std::process::Stdio::inherit())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::inherit())
        .status()
        .context("Failed to start nix-daemon")?;

    if !status.success() {
        anyhow::bail!("Failed to start nix-daemon");
    }

    Ok(())
}

/// Install nix based on the package manager type
pub fn install_nix(pm_type: &PackageManagerType) -> Result<()> {
    match pm_type {
        PackageManagerType::Dnf => install_nix_fedora(),
        PackageManagerType::Pacman => install_nix_arch(),
        PackageManagerType::Apt => install_nix_debian(),
    }
}

/// Detect system architecture for nix flake
pub fn detect_system_arch() -> String {
    let arch = Command::new("uname")
        .arg("-m")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| "x86_64".to_string());

    match arch.as_str() {
        "x86_64" => "x86_64-linux",
        "aarch64" | "arm64" => "aarch64-linux",
        "i686" | "i386" => "i686-linux",
        other => other,
    }
    .to_string()
}

/// Detect the current hostname
#[allow(dead_code)]
pub fn detect_hostname() -> String {
    // Try dcli config hostname first, then system hostname
    if let Ok(h) = std::env::var("DCLI_HOST") {
        return h;
    }
    hostname::get()
        .ok()
        .and_then(|h| h.into_string().ok())
        .unwrap_or_else(|| "localhost".to_string())
}

/// Get the per-host home-manager directory for a given hostname
pub fn home_manager_host_dir(paths: &ConfigPaths, hostname: &str) -> std::path::PathBuf {
    paths.home_manager_dir().join("hosts").join(hostname)
}

/// Check if the per-host structure is being used (hosts/ directory exists)
pub fn use_per_host_structure(paths: &ConfigPaths) -> bool {
    paths.home_manager_dir().join("hosts").exists()
}

/// Install nix on Fedora via dnf
fn install_nix_fedora() -> Result<()> {
    println!("  {} Installing nix via dnf...", "→".blue());

    // Check and install libgit2 if missing
    check_libgit2_fedora()?;

    let status = Command::new("sudo")
        .args(["dnf", "install", "-y", "nix", "nix-daemon"])
        .stdin(std::process::Stdio::inherit())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::inherit())
        .status()
        .context("Failed to install nix packages")?;

    if !status.success() {
        anyhow::bail!("Failed to install nix via dnf");
    }

    println!("  {} Enabling nix-daemon...", "→".blue());

    let status = Command::new("sudo")
        .args(["systemctl", "enable", "--now", "nix-daemon"])
        .stdin(std::process::Stdio::inherit())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::inherit())
        .status()
        .context("Failed to enable nix-daemon")?;

    if !status.success() {
        anyhow::bail!("Failed to enable nix-daemon");
    }

    Ok(())
}

/// Check if libgit2 is installed on Fedora, install if missing
fn check_libgit2_fedora() -> Result<()> {
    // Check if libgit2 is already available
    let has_libgit2 = Command::new("ldconfig")
        .arg("-p")
        .output()
        .map(|out| {
            String::from_utf8_lossy(&out.stdout).contains("libgit2.so")
        })
        .unwrap_or(false);

    if !has_libgit2 {
        println!("  {} Installing libgit2 dependency...", "→".blue());

        let status = Command::new("sudo")
            .args(["dnf", "install", "-y", "libgit2"])
            .stdin(std::process::Stdio::inherit())
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit())
            .status()
            .context("Failed to install libgit2")?;

        if !status.success() {
            anyhow::bail!("Failed to install libgit2");
        }
    }

    Ok(())
}

/// Install nix on Arch via pacman
fn install_nix_arch() -> Result<()> {
    println!("  {} Installing nix via pacman...", "→".blue());

    let status = Command::new("sudo")
        .args(["pacman", "-S", "--needed", "--noconfirm", "nix"])
        .stdin(std::process::Stdio::inherit())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::inherit())
        .status()
        .context("Failed to install nix package")?;

    if !status.success() {
        anyhow::bail!("Failed to install nix via pacman");
    }

    println!("  {} Enabling nix-daemon...", "→".blue());

    let status = Command::new("sudo")
        .args(["systemctl", "enable", "--now", "nix-daemon"])
        .stdin(std::process::Stdio::inherit())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::inherit())
        .status()
        .context("Failed to enable nix-daemon")?;

    if !status.success() {
        anyhow::bail!("Failed to enable nix-daemon");
    }

    Ok(())
}

/// Install nix on Debian/Ubuntu via official installer script
fn install_nix_debian() -> Result<()> {
    println!("  {} Installing nix via official installer...", "→".blue());

    let status = Command::new("sh")
        .args([
            "-c",
            "curl --proto '=https' --tlsv1.2 -sSf -L https://nixos.org/nix/install | sh -s -- --daemon",
        ])
        .stdin(std::process::Stdio::inherit())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::inherit())
        .status()
        .context("Failed to run nix installer")?;

    if !status.success() {
        anyhow::bail!("Failed to install nix via official installer");
    }

    println!("  {} Nix installed. You may need to log out and log back in for PATH changes to take effect.", "→".blue());

    Ok(())
}

/// Setup nix channels (nixpkgs + home-manager)
pub fn setup_channels(nixpkgs_channel: &str, hm_channel: &str) -> Result<()> {
    println!("  {} Setting up nix channels...", "→".blue());

    // Add nixpkgs channel
    println!("  {} Adding nixpkgs channel ({})...", "→".blue(), nixpkgs_channel);
    let status = Command::new("nix-channel")
        .args([
            "--add",
            &format!("https://nixos.org/channels/{}", nixpkgs_channel),
            "nixpkgs",
        ])
        .stdin(std::process::Stdio::inherit())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::inherit())
        .status()
        .context("Failed to add nixpkgs channel")?;

    if !status.success() {
        anyhow::bail!("Failed to add nixpkgs channel");
    }

    // Add home-manager channel
    let hm_url = if hm_channel.starts_with("http") {
        hm_channel.to_string()
    } else {
        format!("https://github.com/nix-community/home-manager/archive/{}.tar.gz", hm_channel)
    };

    println!("  {} Adding home-manager channel ({})...", "→".blue(), hm_channel);
    let status = Command::new("nix-channel")
        .args(["--add", &hm_url, "home-manager"])
        .stdin(std::process::Stdio::inherit())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::inherit())
        .status()
        .context("Failed to add home-manager channel")?;

    if !status.success() {
        anyhow::bail!("Failed to add home-manager channel");
    }

    // Update channels
    println!("  {} Updating channels...", "→".blue());
    let status = Command::new("nix-channel")
        .arg("--update")
        .stdin(std::process::Stdio::inherit())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::inherit())
        .status()
        .context("Failed to update channels")?;

    if !status.success() {
        anyhow::bail!("Failed to update channels");
    }

    Ok(())
}

/// Install home-manager via nix-shell
pub fn install_home_manager() -> Result<()> {
    println!("  {} Installing home-manager...", "→".blue());

    let status = Command::new("nix-shell")
        .args(["<home-manager>", "-A", "install"])
        .stdin(std::process::Stdio::inherit())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::inherit())
        .status()
        .context("Failed to install home-manager")?;

    if !status.success() {
        anyhow::bail!("Failed to install home-manager");
    }

    Ok(())
}

/// Collect all nix packages from all enabled modules and config sources
pub fn collect_nix_packages(config: &Config, paths: &ConfigPaths) -> Result<Vec<String>> {
    let mut packages = Vec::new();
    let mut seen = HashSet::new();

    // Get declared packages from all sources
    let pkg_manager = crate::package::PackageManager::new(paths.clone());
    let declared = pkg_manager.get_declared_packages(config)?;

    for pkg in declared {
        if matches!(pkg.package_type, PackageType::Nix) {
            if seen.insert(pkg.name.clone()) {
                packages.push(pkg.name);
            }
        }
    }

    Ok(packages)
}

/// A nix package declaration resolved into the forms needed by both install
/// modes. `home_manager_expression` is `None` for installables that cannot be
/// represented in `home.packages` (full flake URLs, store paths, etc.).
#[derive(Debug, Clone)]
pub struct ResolvedNixPackage {
    /// Original config entry.
    pub declared: String,
    /// Expression for `home.packages` in `dcli-packages.nix`.
    pub home_manager_expression: Option<String>,
    /// Installable passed to `nix profile add`.
    pub profile_installable: String,
    /// Extra arguments passed to `nix profile add` (for `--override-input`).
    pub profile_extra_args: Vec<String>,
    /// Profile element name fallback used when matching installed packages.
    pub element_name: String,
    /// Flake URL/base without the `#` fragment, when known.
    pub profile_url: Option<String>,
    /// Flake attribute path after `#`, when known.
    pub profile_attr: Option<String>,
    /// Declared `nix_flakes` input name, when this entry references one.
    pub flake_input: Option<String>,
}

/// Collect named flake inputs declared by the host and enabled modules.
pub fn collect_nix_flakes(
    config: &Config,
    paths: &ConfigPaths,
) -> Result<BTreeMap<String, NixFlakeInput>> {
    let mut flakes = config.nix_flakes.clone();

    for module_name in &config.enabled_modules {
        let Some(module_path) = crate::package::find_module_path(&paths.modules_dir(), module_name)
        else {
            continue;
        };

        match crate::config::load_module(&module_path) {
            Ok(module) => {
                let Some(module_flakes) = module.nix_flakes() else {
                    continue;
                };
                for (name, input) in module_flakes {
                    if let Some(existing) = flakes.get(name) {
                        if existing != input {
                            anyhow::bail!(
                                "Conflicting nix_flakes input '{}' declared by the host config and module '{}'",
                                name,
                                module_name
                            );
                        }
                    } else {
                        flakes.insert(name.clone(), input.clone());
                    }
                }
            }
            Err(e) => log::warn!(
                "Failed to load module '{}' while collecting nix_flakes: {}",
                module_name,
                e
            ),
        }
    }

    validate_nix_flakes(&flakes)?;
    Ok(flakes)
}

/// Validate flake input declarations independently of package resolution.
pub fn validate_nix_flakes(flakes: &BTreeMap<String, NixFlakeInput>) -> Result<()> {
    for (name, input) in flakes {
        if name.trim().is_empty() {
            anyhow::bail!("nix_flakes contains an empty input name");
        }
        if matches!(name.as_str(), "nixpkgs" | "home-manager" | "self") {
            anyhow::bail!(
                "nix_flakes.{} uses a reserved input name; choose another name",
                name
            );
        }
        if input.url.trim().is_empty() {
            anyhow::bail!("nix_flakes.{} has an empty url", name);
        }
        if input.url.contains('#') {
            anyhow::bail!(
                "nix_flakes.{} url must not contain a '#' package fragment; reference packages as \"{}#<attr>\" in nix_packages",
                name,
                name
            );
        }
        if input.r#ref.is_some() && input.rev.is_some() {
            anyhow::bail!("nix_flakes.{} sets both ref and rev; choose one", name);
        }
        if input
            .follows
            .iter()
            .any(|(key, value)| key.trim().is_empty() || value.trim().is_empty())
        {
            anyhow::bail!(
                "nix_flakes.{} contains an empty follows key or value",
                name
            );
        }
    }
    Ok(())
}

/// Collect and resolve all declared nix packages for the current config.
pub fn collect_nix_package_specs(
    config: &Config,
    paths: &ConfigPaths,
) -> Result<Vec<ResolvedNixPackage>> {
    let flakes = collect_nix_flakes(config, paths)?;
    let packages = collect_nix_packages(config, paths)?;

    let specs = packages
        .iter()
        .map(|package| resolve_nix_package(&flakes, package))
        .collect::<Result<Vec<_>>>()?;

    validate_nix_package_specs(config, &specs)?;
    Ok(specs)
}

/// Check that resolved package entries are valid for the selected install mode.
pub fn validate_nix_package_specs(config: &Config, specs: &[ResolvedNixPackage]) -> Result<()> {
    if config.nix.home_manager_enabled && !config.nix.flake_enabled {
        for spec in specs {
            if spec.flake_input.is_some() {
                anyhow::bail!(
                    "nix package '{}' uses flake input '{}' but Home Manager flake mode is disabled.\n  Set nix.flake_enabled = true or use standalone nix_profile_enabled instead.",
                    spec.declared,
                    spec.flake_input.as_deref().unwrap_or("unknown")
                );
            }
        }
    }

    if config.nix.home_manager_enabled {
        for spec in specs {
            if spec.home_manager_expression.is_none() {
                anyhow::bail!(
                    "nix package '{}' is a full flake installable, which cannot be used in Home Manager mode.\n  Declare a named input in nix_flakes and reference it as \"<input>#<attr>\" instead.",
                    spec.declared
                );
            }
        }
    }

    Ok(())
}

/// Resolve a declared nix package entry for Home Manager and nix profile.
pub fn resolve_nix_package(
    flakes: &BTreeMap<String, NixFlakeInput>,
    package: &str,
) -> Result<ResolvedNixPackage> {
    let declared = package.trim().to_string();

    if let Some((input_name, attr)) = parse_flake_input_reference(flakes, &declared) {
        let input = flakes
            .get(&input_name)
            .context("flake input disappeared during package resolution")?;
        let url = input.resolved_url();
        let attr = if attr.trim().is_empty() {
            "default".to_string()
        } else {
            attr.trim().to_string()
        };
        let home_manager_expression = Some(format!(
            "inputs.{}.{}",
            nix_attr_name(&input_name),
            flake_home_manager_attr(&attr)
        ));

        let mut profile_extra_args = Vec::new();
        for (follow_input, target) in &input.follows {
            let target_url = flakes
                .get(target)
                .map(|target_input| target_input.resolved_url())
                .unwrap_or_else(|| target.clone());
            profile_extra_args.push("--override-input".to_string());
            profile_extra_args.push(follow_input.clone());
            profile_extra_args.push(target_url);
        }

        return Ok(ResolvedNixPackage {
            declared,
            home_manager_expression,
            profile_installable: format!("{}#{}", url, attr),
            profile_extra_args,
            element_name: attr.rsplit('.').next().unwrap_or(&attr).to_string(),
            profile_url: Some(url),
            profile_attr: Some(attr),
            flake_input: Some(input_name),
        });
    }

    let profile_installable = nix_profile_installable(&declared);
    let (profile_url, profile_attr) = split_profile_installable(&profile_installable);
    let home_manager_expression = if is_nix_installable(&declared) {
        None
    } else {
        Some(declared.clone())
    };

    Ok(ResolvedNixPackage {
        declared,
        home_manager_expression,
        profile_installable,
        profile_extra_args: Vec::new(),
        element_name: nix_profile_element_name(package),
        profile_url,
        profile_attr,
        flake_input: None,
    })
}

fn parse_flake_input_reference(
    flakes: &BTreeMap<String, NixFlakeInput>,
    package: &str,
) -> Option<(String, String)> {
    if let Some((prefix, attr)) = package.split_once('#') {
        if flakes.contains_key(prefix) {
            return Some((prefix.to_string(), attr.to_string()));
        }
    }
    if flakes.contains_key(package) {
        return Some((package.to_string(), "default".to_string()));
    }
    None
}

/// Attribute path used inside a Home Manager module. Bare package names are
/// expanded to `packages.<system>.<name>`; explicit output paths pass through.
fn flake_home_manager_attr(attr: &str) -> String {
    if attr.starts_with("packages.")
        || attr.starts_with("legacyPackages.")
        || attr.starts_with("defaultPackage.")
    {
        attr.to_string()
    } else {
        format!("packages.${{pkgs.stdenv.hostPlatform.system}}.{}", attr)
    }
}

/// Render a Nix attribute name, quoting names that are not simple identifiers.
pub(crate) fn nix_attr_name(name: &str) -> String {
    let mut chars = name.chars();
    let valid_start = matches!(
        chars.next(),
        Some(c) if c.is_ascii_alphabetic() || c == '_'
    );
    let valid_rest = chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '\'');
    if valid_start && valid_rest {
        name.to_string()
    } else {
        format!("\"{}\"", escape_nix_string(name))
    }
}

pub(crate) fn escape_nix_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '$' if chars.peek() == Some(&'{') => out.push_str("\\$"),
            _ => out.push(ch),
        }
    }
    out
}

fn split_profile_installable(installable: &str) -> (Option<String>, Option<String>) {
    if let Some((url, attr)) = installable.split_once('#') {
        if !url.is_empty() && !attr.is_empty() {
            return (Some(url.to_string()), Some(attr.to_string()));
        }
    }
    (None, None)
}

fn normalize_flake_url(url: &str) -> String {
    let url = url.trim();
    let url = url.strip_prefix("flake:").unwrap_or(url);
    let url = url
        .split(|c| c == '?' || c == '#')
        .next()
        .unwrap_or(url);
    url.trim_end_matches('/').to_string()
}

fn query_param<'a>(query: &'a str, name: &str) -> Option<&'a str> {
    query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        if key == name {
            Some(value)
        } else {
            None
        }
    })
}

/// Compare two flake URLs, taking `ref`/`rev` query parameters into account
/// when both sides expose them. Nix may omit the query from `originalUrl` for
/// older profile entries, so the base URL is still accepted.
fn flake_urls_match(declared: &str, actual: &str) -> bool {
    if normalize_flake_url(actual) != normalize_flake_url(declared) {
        return false;
    }

    let declared_query = declared.split_once('?').map(|(_, query)| query).unwrap_or("");
    let actual_query = actual.split_once('?').map(|(_, query)| query).unwrap_or("");
    if declared_query.is_empty() || actual_query.is_empty() {
        return true;
    }

    for key in ["rev", "ref"] {
        if let (Some(declared_value), Some(actual_value)) = (
            query_param(declared_query, key),
            query_param(actual_query, key),
        ) {
            if declared_value != actual_value {
                return false;
            }
        }
    }

    true
}

fn flake_attr_matches(declared: &str, actual: &str) -> bool {
    declared == actual
        || actual.ends_with(&format!(".{}", declared))
        || declared.ends_with(&format!(".{}", actual))
}

/// Whether a live profile element refers to the same flake source/attribute,
/// even if its locked revision differs.
pub fn profile_element_is_same_source(
    element: &NixProfileElement,
    spec: &ResolvedNixPackage,
) -> bool {
    let (Some(declared_url), Some(declared_attr)) = (&spec.profile_url, &spec.profile_attr)
    else {
        return false;
    };
    let (Some(actual_url), Some(actual_attr)) = (
        element.original_url.as_deref(),
        element.attr_path.as_deref(),
    ) else {
        return false;
    };

    normalize_flake_url(actual_url) == normalize_flake_url(declared_url)
        && flake_attr_matches(declared_attr, actual_attr)
}

/// Whether a live `nix profile` element satisfies a resolved declaration.
pub fn profile_element_matches(
    element: &NixProfileElement,
    spec: &ResolvedNixPackage,
) -> bool {
    if let (Some(declared_url), Some(declared_attr)) = (&spec.profile_url, &spec.profile_attr) {
        if let Some(actual_url) = element.original_url.as_deref() {
            if flake_urls_match(declared_url, actual_url) {
                if let Some(actual_attr) = element.attr_path.as_deref() {
                    if flake_attr_matches(declared_attr, actual_attr) {
                        return true;
                    }
                }
                if element.name == spec.element_name {
                    return true;
                }
            }
        }

        // A non-nixpkgs URL that did not match must not fall back to a bare
        // name comparison; that could match an unrelated package.
        if normalize_flake_url(declared_url) != "nixpkgs" {
            return false;
        }
    }

    element.name == spec.element_name
        || nix_profile_element_name(&element.name) == nix_profile_element_name(&spec.declared)
}

/// Collect GUI nix packages from the host config and enabled modules
pub fn collect_nix_gui_packages(
    config: &Config,
    paths: &ConfigPaths,
) -> Result<Vec<NixGuiPackage>> {
    let mut packages: Vec<NixGuiPackage> = Vec::new();

    for pkg in &config.nix_gui_packages {
        if !packages.iter().any(|p| p.name == pkg.name) {
            packages.push(pkg.clone());
        }
    }

    for pkg in &config.nix_wrapped_packages {
        if !packages.iter().any(|p| p.name == pkg.name) {
            packages.push(pkg.clone());
        }
    }

    for module_name in &config.enabled_modules {
        let Some(module_path) = crate::package::find_module_path(&paths.modules_dir(), module_name)
        else {
            continue; // get_declared_packages already warns about missing modules
        };

        match crate::config::load_module(&module_path) {
            Ok(module) => {
                for pkg in module.nix_gui_packages() {
                    if !packages.iter().any(|p| p.name == pkg.name) {
                        packages.push(pkg.clone());
                    }
                }
                for pkg in module.nix_wrapped_packages() {
                    if !packages.iter().any(|p| p.name == pkg.name) {
                        packages.push(pkg.clone());
                    }
                }
            }
            Err(e) => log::warn!("Failed to load module '{}': {}", module_name, e),
        }
    }

    Ok(packages)
}

/// Find a desktop entry for a package in the nix profile (username-based)
fn find_profile_desktop_file(pkg: &str) -> Option<std::path::PathBuf> {
    let home = home_dir()?;
    let apps_dir = home.join(".nix-profile/share/applications");
    let needle = pkg.to_ascii_lowercase();

    std::fs::read_dir(&apps_dir)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .map(|name| {
                    name.ends_with(".desktop") && name.to_ascii_lowercase().contains(&needle)
                })
                .unwrap_or(false)
        })
}

/// Directory (relative to $HOME) holding symlinks to the host graphics
/// libraries used by wrapped GUI apps.
const NIX_GUI_LIBS_DIR: &str = ".local/share/dcli/nix-gui-libs";

/// Host library directories, in search order.
const HOST_LIB_DIRS: &[&str] = &["/usr/lib64", "/usr/lib/x86_64-linux-gnu", "/usr/lib"];

/// Host sonames that should override the Nix-provided graphics stack.
///
/// This includes both the Mesa/libglvnd stack used by AMD/Intel and the NVIDIA
/// proprietary libraries. The generated wrapper picks the matching vendor at
/// launch, so a home directory shared between machines with different GPUs
/// keeps working.
///
/// libc/libm/libstdc++ are deliberately absent: putting those on
/// LD_LIBRARY_PATH shadows the Nix glibc and breaks apps whose dependencies
/// are built against a newer glibc than the host (e.g. glslang requiring
/// GLIBC_2.44 on a Fedora host with glibc 2.43).
const HOST_GRAPHICS_LIB_PREFIXES: &[&str] = &[
    "libGL.so",
    "libGLX.so",
    "libGLX_",
    "libGLdispatch.so",
    "libOpenGL.so",
    "libEGL.so",
    "libEGL_",
    "libGLESv2.so",
    "libgbm.so",
    "libvulkan.so",
    "libglapi.so",
    // Userspace DRM used by the host Mesa driver. Keeping these next to the
    // host libEGL/libgbm avoids mixing host Mesa with the Nix libdrm.
    "libdrm.so",
    "libdrm_amdgpu.so",
    "libdrm_intel.so",
    "libdrm_radeon.so",
    // Host Mesa/GLX/Vulkan dependencies. The Nix dynamic loader uses the Nix
    // glibc's own cache, so these host libraries must live in the wrapper
    // directory next to libEGL_mesa/libGLX_mesa instead of relying on
    // /usr/lib64 being on the default search path.
    "libgallium",
    "libLLVM.so",
    "libexpat.so",
    "libX11.so",
    "libX11-xcb.so",
    "libXext.so",
    "libXxf86vm.so",
    "libXau.so",
    "libXdmcp.so",
    "libxcb.so",
    "libxcb-randr.so",
    "libxcb-xfixes.so",
    "libxcb-shm.so",
    "libxcb-dri3.so",
    "libxcb-present.so",
    "libxcb-sync.so",
    "libxcb-glx.so",
    "libxshmfence.so",
    "libwayland-client.so",
    "libz.so",
    "libzstd.so",
    "libSPIRV-Tools.so",
    "libsensors.so",
    "libelf.so",
    "libpciaccess.so",
    "libdisplay-info.so",
    "libudev.so",
    "libffi.so",
    "libedit.so",
    "libxml2.so",
    "libtinfo.so",
    "liblzma.so",
    // NVIDIA proprietary driver.
    "libcuda.so",
    "libnvcuvid.so",
    "libnvoptix.so",
    "libnvidia-",
];

/// Build the host-graphics symlink directory used by the wrappers.
///
/// Nix-built GUI apps on non-NixOS need the host GPU driver libraries, but
/// adding the whole host library directory to LD_LIBRARY_PATH also shadows
/// the Nix glibc of their dependencies. Exposing only the graphics sonames
/// keeps the host drivers available without breaking Nix-built libraries.
fn prepare_host_graphics_libs(home: &Path) -> Result<()> {
    let lib_dir = home.join(NIX_GUI_LIBS_DIR);

    // Rebuild from scratch so libraries from a previous driver version don't
    // linger after an update.
    if lib_dir.exists() {
        std::fs::remove_dir_all(&lib_dir)
            .with_context(|| format!("Failed to clear {}", lib_dir.display()))?;
    }
    std::fs::create_dir_all(&lib_dir)
        .with_context(|| format!("Failed to create {}", lib_dir.display()))?;

    for &dir in HOST_LIB_DIRS {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let file_name = entry.file_name();
            let Some(name) = file_name.to_str() else {
                continue;
            };
            if !HOST_GRAPHICS_LIB_PREFIXES
                .iter()
                .any(|prefix| name.starts_with(*prefix))
            {
                continue;
            }

            let dst = lib_dir.join(name);
            // First directory in HOST_LIB_DIRS wins, matching the old
            // LD_LIBRARY_PATH order.
            if dst.symlink_metadata().is_ok() {
                continue;
            }

            let src = entry.path();
            if !src.is_file() {
                continue;
            }

            std::os::unix::fs::symlink(&src, &dst).with_context(|| {
                format!("Failed to link {} -> {}", dst.display(), src.display())
            })?;
        }
    }

    Ok(())
}

/// Write the host-library wrapper for a GUI nix package.
///
/// Nix-built GUI apps on non-NixOS resolve their GL/EGL libraries from the
/// Nix store, which can break against host GPU driver updates (observed on
/// Fedora with NVIDIA 615.78 + GTK4: "Failed to create EGL display").
/// The wrapper points LD_LIBRARY_PATH at the curated host graphics directory
/// (see `prepare_host_graphics_libs`) so the host drivers are used without
/// shadowing the Nix glibc. Any inherited LD_LIBRARY_PATH is deliberately
/// dropped: it takes precedence over DT_RUNPATH, so a session-wide value like
/// `/usr/lib64:/usr/lib` makes Nix-built dependencies resolve the host glibc
/// and fail with "version `GLIBC_2.44' not found". The wrapper also detects
/// the active GPU at launch and pins the GL/Vulkan vendor, so leftover drivers
/// from a previous GPU or a shared home directory with a different GPU do not
/// select the wrong stack.
///
/// A home directory can be shared with hosts where the nix profile does not
/// contain the app. In that case the wrapper falls back to the distro binary
/// on PATH instead of failing on a missing nix store path.
fn write_gui_wrapper(pkg: &str, wrapper: &Path) -> Result<()> {
    let script = format!(
        r#"#!/bin/sh
# Generated by dcli — launches {pkg} with the host GPU/GL libraries.
# Falls back to the distro-installed binary when this host's nix profile does
# not contain {pkg}, so a home directory shared with a non-nix host keeps
# working.
# Only the curated host graphics libraries are put on LD_LIBRARY_PATH.
# Inherited entries are intentionally dropped: LD_LIBRARY_PATH overrides the
# Nix RUNPATH, so host glibc dirs (/usr/lib64, ...) would shadow the Nix glibc
# used by {pkg}.
nix_gui_libs="$HOME/{libs_dir}"
nix_bin="$HOME/.nix-profile/bin/{pkg}"

# Pick the host driver stack that matches the active GPU. This is detected at
# launch rather than baked in at sync time so a home directory shared between
# machines with different GPUs keeps working.
has_nvidia=0
has_amd=0
has_intel=0
for dev in /sys/bus/pci/devices/*; do
    [ -r "$dev/class" ] || continue
    case "$(cat "$dev/class" 2>/dev/null)" in
        0x03*)
            case "$(cat "$dev/vendor" 2>/dev/null)" in
                0x10de) has_nvidia=1 ;;
                0x1002) has_amd=1 ;;
                0x8086) has_intel=1 ;;
            esac
            ;;
    esac
done

if [ "$has_nvidia" = 1 ] && [ "$has_amd" = 0 ] && [ "$has_intel" = 0 ]; then
    export __GLX_VENDOR_LIBRARY_NAME="nvidia"
elif [ "$has_amd" = 1 ] || [ "$has_intel" = 1 ]; then
    export __GLX_VENDOR_LIBRARY_NAME="mesa"
    if [ -r /usr/share/glvnd/egl_vendor.d/50_mesa.json ]; then
        export __EGL_VENDOR_LIBRARY_FILENAMES="/usr/share/glvnd/egl_vendor.d/50_mesa.json"
    fi
    if [ "$has_amd" = 1 ] && [ -r /usr/share/vulkan/icd.d/radeon_icd.x86_64.json ]; then
        export VK_DRIVER_FILES="/usr/share/vulkan/icd.d/radeon_icd.x86_64.json"
        export VK_ICD_FILENAMES="$VK_DRIVER_FILES"
    elif [ "$has_intel" = 1 ] && [ -r /usr/share/vulkan/icd.d/intel_icd.x86_64.json ]; then
        export VK_DRIVER_FILES="/usr/share/vulkan/icd.d/intel_icd.x86_64.json"
        export VK_ICD_FILENAMES="$VK_DRIVER_FILES"
    fi
fi

if [ -x "$nix_bin" ]; then
    export LD_LIBRARY_PATH="$nix_gui_libs"
    exec "$nix_bin" "$@"
fi

# Resolve a native install without matching this wrapper or the nix profile.
old_ifs=$IFS
IFS=:
for dir in $PATH; do
    [ -n "$dir" ] || continue
    case "$dir" in
        "$HOME/.local/bin"|"$HOME/.local/bin/"|"$HOME/.nix-profile/bin"|"$HOME/.nix-profile/bin/") continue ;;
    esac
    if [ -x "$dir/{pkg}" ]; then
        IFS=$old_ifs
        exec "$dir/{pkg}" "$@"
    fi
done
IFS=$old_ifs

echo "{pkg}: not found in the nix profile or on PATH" >&2
exit 127
"#,
        pkg = pkg,
        libs_dir = NIX_GUI_LIBS_DIR
    );

    if let Some(parent) = wrapper.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create {}", parent.display()))?;
    }
    std::fs::write(wrapper, script)
        .with_context(|| format!("Failed to write wrapper {}", wrapper.display()))?;

    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(wrapper, std::fs::Permissions::from_mode(0o755))
        .with_context(|| format!("Failed to chmod {}", wrapper.display()))?;

    Ok(())
}

/// Copy a profile desktop entry into ~/.local/share/applications with Exec
/// pointing at the wrapper, so launchers run the protected binary.
fn rewrite_desktop_entry(src: &Path, wrapper: &Path) -> Result<std::path::PathBuf> {
    let home = home_dir().context("Cannot determine home directory")?;
    let dst_dir = home.join(".local/share/applications");
    std::fs::create_dir_all(&dst_dir)
        .with_context(|| format!("Failed to create {}", dst_dir.display()))?;

    let name = src
        .file_name()
        .context("Invalid desktop entry path")?;
    let dst = dst_dir.join(name);

    let content = std::fs::read_to_string(src)
        .with_context(|| format!("Failed to read {}", src.display()))?;

    let mut out = String::with_capacity(content.len() + 64);
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("Exec=") {
            // Point the launcher at the wrapper, keeping any arguments
            let args = rest.split_once(' ').map(|(_, args)| args).unwrap_or("");
            if args.is_empty() {
                out.push_str(&format!("Exec={}\n", wrapper.display()));
            } else {
                out.push_str(&format!("Exec={} {}\n", wrapper.display(), args));
            }
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }

    // Write via a temp file and rename over the target: rename replaces the
    // directory entry itself, so it works even when the existing file is
    // read-only or a symlink into the (read-only) nix store.
    let tmp = dst.with_extension("desktop.dcli-tmp");
    std::fs::write(&tmp, out).with_context(|| format!("Failed to write {}", tmp.display()))?;
    std::fs::rename(&tmp, &dst).with_context(|| format!("Failed to replace {}", dst.display()))?;

    Ok(dst)
}

/// Ensure nix GUI packages are launchable and render correctly: create
/// host-library wrappers in ~/.local/bin and point their desktop entries at
/// the wrappers so app launchers run the protected binary.
pub fn sync_nix_gui_integration(
    config: &Config,
    paths: &ConfigPaths,
    dry_run: bool,
    json: bool,
) -> Result<()> {
    let gui_packages = collect_nix_gui_packages(config, paths)?;

    if gui_packages.is_empty() || json {
        return Ok(());
    }

    let home = match home_dir() {
        Some(home) => home,
        None => return Ok(()),
    };

    // Refresh the curated host-graphics library directory before writing the
    // wrappers (dry runs must not touch the filesystem).
    if !dry_run && gui_packages.iter().any(|pkg| pkg.wrapper) {
        prepare_host_graphics_libs(&home)?;
    }

    println!();
    println!("{}", "Nix GUI integration:".blue());

    for pkg in &gui_packages {
        let wrapper = home.join(".local/bin").join(&pkg.name);

        // Some apps (e.g. GTK2-based ones) abort when host libraries are
        // mixed into the Nix stack; they can opt out of the wrapper.
        if !pkg.wrapper {
            if dry_run {
                println!(
                    "  → {}: would use the nix binary directly (no wrapper)",
                    pkg.name
                );
                continue;
            }

            let mut removed = Vec::new();
            if wrapper.exists() && std::fs::remove_file(&wrapper).is_ok() {
                removed.push("wrapper");
            }
            if let Some(src) = find_profile_desktop_file(&pkg.name) {
                if let Some(name) = src.file_name() {
                    let dst = home.join(".local/share/applications").join(name);
                    if dst.exists() && std::fs::remove_file(&dst).is_ok() {
                        removed.push("desktop entry");
                    }
                }
            }

            if removed.is_empty() {
                println!(
                    "  {} {} → unwrapped (nix binary used directly)",
                    "✓".green(),
                    pkg.name
                );
            } else {
                println!(
                    "  {} {} → unwrapped (removed stale {})",
                    "✓".green(),
                    pkg.name,
                    removed.join(" + ")
                );
            }
            continue;
        }

        if dry_run {
            println!(
                "  → {}: would create wrapper {}",
                pkg.name,
                wrapper.display()
            );
            continue;
        }

        write_gui_wrapper(&pkg.name, &wrapper)?;

        match find_profile_desktop_file(&pkg.name) {
            Some(src) => match rewrite_desktop_entry(&src, &wrapper) {
                Ok(dst) => {
                    let file = dst
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string();
                    println!("  {} {} → wrapper + {}", "✓".green(), pkg.name, file);
                }
                Err(e) => {
                    println!(
                        "  {} {} → wrapper (desktop entry failed: {})",
                        "!".yellow(),
                        pkg.name,
                        e
                    );
                }
            },
            None => {
                println!(
                    "  {} {} → wrapper (no desktop entry in profile)",
                    "✓".green(),
                    pkg.name
                );
            }
        }
    }

    if !dry_run {
        // Best-effort: refresh the desktop database so launchers pick it up
        let _ = Command::new("update-desktop-database")
            .arg(home.join(".local/share/applications"))
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }

    Ok(())
}

/// Generate dcli-packages.nix file
pub fn generate_dcli_packages_nix(packages: &[String], output_path: &Path) -> Result<()> {
    let mut content =
        String::from("{ pkgs, inputs ? {}, ... }:\n{\n  home.packages = with pkgs; [\n");

    for pkg in packages {
        content.push_str(&format!("    {}\n", pkg));
    }

    content.push_str("  ];\n}\n");

    std::fs::write(output_path, &content)
        .with_context(|| format!("Failed to write {}", output_path.display()))?;

    Ok(())
}

/// Generate shared home.nix template with per-host support (for new per-host structure)
pub fn generate_shared_home_nix(output_path: &Path) -> Result<()> {
    if output_path.exists() {
        return Ok(());
    }

    let content = r#"{ config, pkgs, lib, hostname, ... }:
{
  imports =
    [ ./hosts/${hostname}/dcli-packages.nix ]
    ++ lib.optionals (builtins.pathExists ./hosts/${hostname}/packages.nix) [
      ./hosts/${hostname}/packages.nix
    ];

  programs.home-manager.enable = true;
  news.display = "silent";

  home.username = "changeme";
  home.homeDirectory = "/home/changeme";
  home.stateVersion = "25.05";
  home.enableNixpkgsReleaseCheck = false;

  home.sessionVariables = {
    # EDITOR = "nvim";
  };
}
"#;

    std::fs::write(output_path, content)
        .with_context(|| format!("Failed to write {}", output_path.display()))?;

    Ok(())
}

/// Generate home.nix template (legacy flat structure)
pub fn generate_home_nix_template(username: &str, home_dir: &str, output_path: &Path) -> Result<()> {
    if output_path.exists() {
        return Ok(());
    }

    let content = format!(
        r#"{{ config, pkgs, ... }}:

{{
  home.username = "{}";
  home.homeDirectory = "{}";
  home.stateVersion = "25.05";
  home.enableNixpkgsReleaseCheck = false;

  imports = [
    ./dcli-packages.nix
    # Add your own imports here:
    # ./packages.nix
    # ./dev.nix
  ];

  # Home Manager can also manage your environment variables
  home.sessionVariables = {{
    # EDITOR = "nvim";
  }};

  programs.home-manager.enable = true;

  # Suppress home-manager news
  news.display = "silent";
}}
"#,
        username, home_dir
    );

    std::fs::write(output_path, &content)
        .with_context(|| format!("Failed to write {}", output_path.display()))?;

    Ok(())
}

/// Generate per-host flake.nix that discovers hosts from subdirectories
pub fn generate_per_host_flake_nix(system_arch: &str, output_path: &Path) -> Result<()> {
    let content = format!(
        r#"{{ description = "Home Manager configuration managed by dcli"; inputs = {{
  nixpkgs.url = "github:nixos/nixpkgs/nixos-unstable";
  home-manager.url = "github:nix-community/home-manager";
  home-manager.inputs.nixpkgs.follows = "nixpkgs";
  # BEGIN dcli-flake-inputs
  # END dcli-flake-inputs
}}; outputs = {{ self, nixpkgs, home-manager, ... }}:
  let
    system = "{system_arch}";
    pkgs = import nixpkgs {{
      inherit system;
      config.allowUnfree = true;
    }};
    hosts = builtins.readDir ./hosts;
    mkHost = hostname: home-manager.lib.homeManagerConfiguration {{
      inherit pkgs;
      extraSpecialArgs = {{ inherit hostname; inputs = self.inputs; }};
      modules = [ ./home.nix ];
    }};
  in {{
    homeConfigurations = builtins.mapAttrs (name: _: mkHost name) hosts;
  }}; }}
"#,
        system_arch = system_arch,
    );

    std::fs::write(output_path, &content)
        .with_context(|| format!("Failed to write {}", output_path.display()))?;

    Ok(())
}

/// Generate flake.nix for single host (legacy flat structure)
#[allow(dead_code)]
pub fn generate_flake_nix(username: &str, system_arch: &str, output_path: &Path) -> Result<()> {
    let content = format!(
        r#"{{ description = "Home Manager configuration managed by dcli"; inputs = {{
  nixpkgs.url = "github:nixos/nixpkgs/nixos-unstable";
  home-manager.url = "github:nix-community/home-manager";
  home-manager.inputs.nixpkgs.follows = "nixpkgs";
  # BEGIN dcli-flake-inputs
  # END dcli-flake-inputs
}}; outputs = {{ self, nixpkgs, home-manager, ... }}:
  let
    system = "{system_arch}";
    pkgs = import nixpkgs {{
      inherit system;
      config.allowUnfree = true;
    }};
  in {{
    homeConfigurations."{username}" = home-manager.lib.homeManagerConfiguration {{
      inherit pkgs;
      extraSpecialArgs = {{ inputs = self.inputs; }};
      modules = [ ./home.nix ];
    }};
  }}; }}
"#,
        system_arch = system_arch,
        username = username,
    );

    std::fs::write(output_path, &content)
        .with_context(|| format!("Failed to write {}", output_path.display()))?;

    Ok(())
}

/// Generate flake.lock by running nix flake lock
pub fn generate_flake_lock(paths: &ConfigPaths) -> Result<()> {
    let hm_dir = paths.home_manager_dir();
    let flake_nix = hm_dir.join("flake.nix");

    if !flake_nix.exists() {
        anyhow::bail!("flake.nix not found at {}", flake_nix.display());
    }

    println!("  {} Running nix flake lock...", "→".blue());

    let status = Command::new(nix_command())
        .args(["flake", "lock"])
        .current_dir(&hm_dir)
        .stdin(std::process::Stdio::inherit())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::inherit())
        .status()
        .context("Failed to run nix flake lock")?;

    if !status.success() {
        anyhow::bail!("nix flake lock failed");
    }

    println!("  {} Generated flake.lock", "✓".green());

    Ok(())
}

const FLAKE_INPUTS_BEGIN: &str = "# BEGIN dcli-flake-inputs";
const FLAKE_INPUTS_END: &str = "# END dcli-flake-inputs";

/// Update the dcli-managed input block inside the Home Manager `flake.nix`.
///
/// Entries are upserted rather than replaced wholesale, so syncing a host that
/// declares no inputs does not remove inputs used by another host sharing the
/// same Home Manager flake.
pub fn update_home_manager_flake_inputs(
    paths: &ConfigPaths,
    flakes: &BTreeMap<String, NixFlakeInput>,
) -> Result<bool> {
    if flakes.is_empty() {
        return Ok(false);
    }

    let flake_path = paths.home_manager_dir().join("flake.nix");
    let mut content = std::fs::read_to_string(&flake_path)
        .with_context(|| format!("Failed to read {}", flake_path.display()))?;
    let original = content.clone();

    let mut managed_lines: Vec<String> = Vec::new();
    let block_start = content.find(FLAKE_INPUTS_BEGIN);
    let block_end_marker = content.find(FLAKE_INPUTS_END);
    if block_start.is_some() != block_end_marker.is_some() {
        anyhow::bail!(
            "Malformed dcli flake input block in {}: expected both begin and end markers",
            flake_path.display()
        );
    }

    if let (Some(start), Some(end)) = (block_start, block_end_marker) {
        if end < start {
            anyhow::bail!(
                "Malformed dcli flake input block in {}",
                flake_path.display()
            );
        }

        let block_end = content[end..]
            .find('\n')
            .map(|offset| end + offset + 1)
            .unwrap_or(content.len());
        let existing = content[start..block_end].to_string();
        let new_names: HashSet<&str> = flakes.keys().map(String::as_str).collect();

        for line in existing.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let Some(name) = flake_input_name_from_line(trimmed) else {
                continue;
            };
            if !new_names.contains(name) {
                managed_lines.push(format!("  {}", trimmed));
            }
        }

        let start_line = content[..start].rfind('\n').map(|i| i + 1).unwrap_or(start);
        content.replace_range(start_line..block_end, "");
    }

    for name in flakes.keys() {
        if content
            .lines()
            .any(|line| flake_input_name_from_line(line.trim()) == Some(name.as_str()))
        {
            anyhow::bail!(
                "{} already declares flake input '{}' outside the dcli-managed block; remove it or rename the nix_flakes input",
                flake_path.display(),
                name
            );
        }
    }

    for (name, input) in flakes {
        managed_lines.extend(flake_input_lines(name, input));
    }

    let mut block = String::new();
    block.push_str(FLAKE_INPUTS_BEGIN);
    block.push('\n');
    for line in &managed_lines {
        block.push_str(line);
        block.push('\n');
    }
    block.push_str(FLAKE_INPUTS_END);
    block.push('\n');

    if let Some(inputs_pos) = content.find("inputs = {") {
        let insert_at = inputs_pos + "inputs = {".len();
        content.insert_str(insert_at, &format!("\n{}", block));
    } else {
        anyhow::bail!(
            "Could not find an `inputs = {{ ... }}` block in {}.\n  Add the dcli flake input block manually or recreate the flake with `dcli init --nix-init`.",
            flake_path.display()
        );
    }

    // Make flake inputs available to Home Manager modules.
    if content.contains("extraSpecialArgs = { inherit hostname; };") {
        content = content.replace(
            "extraSpecialArgs = { inherit hostname; };",
            "extraSpecialArgs = { inherit hostname; inputs = self.inputs; };",
        );
    } else if !content.contains("inputs = self.inputs")
        && !content.contains("inherit (self) inputs")
    {
        log::warn!(
            "Could not wire flake inputs into {}. Add `inputs = self.inputs;` to extraSpecialArgs in the Home Manager configuration.",
            flake_path.display()
        );
    }

    if content != original {
        std::fs::write(&flake_path, &content)
            .with_context(|| format!("Failed to write {}", flake_path.display()))?;
        Ok(true)
    } else {
        Ok(false)
    }
}

/// Whether `flake.nix` passes its inputs to Home Manager modules.
pub fn flake_passes_inputs(paths: &ConfigPaths) -> bool {
    std::fs::read_to_string(paths.home_manager_dir().join("flake.nix"))
        .map(|content| {
            content.contains("inputs = self.inputs")
                || content.contains("inherit (self) inputs")
                || content.contains("inherit inputs")
        })
        .unwrap_or(false)
}

fn flake_input_name_from_line(line: &str) -> Option<&str> {
    let (lhs, _) = line.split_once('=')?;
    let lhs = lhs.trim();
    if let Some(rest) = lhs.strip_prefix('"') {
        let end = rest.find('"')?;
        return Some(&rest[..end]);
    }
    let (name, _) = lhs.split_once('.')?;
    Some(name)
}

fn flake_input_lines(name: &str, input: &NixFlakeInput) -> Vec<String> {
    let mut lines = vec![format!(
        "  {}.url = \"{}\";",
        nix_attr_name(name),
        escape_nix_string(&input.resolved_url())
    )];

    for (follow_input, target) in &input.follows {
        lines.push(format!(
            "  {}.inputs.{}.follows = \"{}\";",
            nix_attr_name(name),
            nix_attr_name(follow_input),
            escape_nix_string(target)
        ));
    }

    lines
}

/// Run home-manager switch
pub fn home_manager_switch(paths: &ConfigPaths, config: &Config) -> Result<()> {
    let hm_dir = paths.home_manager_dir();
    let home_nix = hm_dir.join("home.nix");

    if !home_nix.exists() {
        anyhow::bail!("home.nix not found at {}", home_nix.display());
    }

    println!();
    println!("{}", "=== Home Manager Switch ===".blue().bold());
    println!();

    let status = if config.nix.flake_enabled {
        let flake_nix = hm_dir.join("flake.nix");
        if !flake_nix.exists() {
            anyhow::bail!("flake.nix not found at {}. Run 'dcli init --nix-init' to set up flakes.", flake_nix.display());
        }

        // Use the hostname from dcli config for the flake target
        let flake_target = if use_per_host_structure(paths) {
            config.host.clone()
        } else {
            std::env::var("USER")
                .or_else(|_| std::env::var("LOGNAME"))
                .unwrap_or_else(|_| "user".to_string())
        };

        Command::new(home_manager_command())
            .args([
                "switch",
                "--flake",
                &format!("{}#{}", hm_dir.to_str().unwrap(), flake_target),
            ])
            .stdin(std::process::Stdio::inherit())
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit())
            .status()
            .context("Failed to run home-manager switch")?
    } else {
        Command::new(home_manager_command())
            .args(["switch", "-f", home_nix.to_str().unwrap()])
            .stdin(std::process::Stdio::inherit())
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit())
            .status()
            .context("Failed to run home-manager switch")?
    };

    if !status.success() {
        anyhow::bail!("home-manager switch failed");
    }

    println!();
    println!("{}", "✓ Home Manager switch complete!".green());

    Ok(())
}

/// Update nix channels/flake inputs and run home-manager switch
pub fn home_manager_update(paths: &ConfigPaths, config: &Config) -> Result<()> {
    if config.nix.flake_enabled {
        println!("{}", "=== Updating Flake Inputs ===".blue().bold());
        println!();

        let hm_dir = paths.home_manager_dir();
        let status = Command::new(nix_command())
            .args(["flake", "update"])
            .current_dir(&hm_dir)
            .stdin(std::process::Stdio::inherit())
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit())
            .status()
            .context("Failed to run nix flake update")?;

        if !status.success() {
            anyhow::bail!("nix flake update failed");
        }
    } else {
        println!("{}", "=== Updating Nix Channels ===".blue().bold());
        println!();

        let status = Command::new("nix-channel")
            .arg("--update")
            .stdin(std::process::Stdio::inherit())
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit())
            .status()
            .context("Failed to update nix channels")?;

        if !status.success() {
            anyhow::bail!("Failed to update nix channels");
        }
    }

    println!();
    home_manager_switch(paths, config)
}

/// Search nixpkgs for a package
pub fn nix_search(query: &str) -> Result<()> {
    let status = Command::new(nix_command())
        .args(["search", "nixpkgs", query])
        .stdin(std::process::Stdio::inherit())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::inherit())
        .status()
        .context("Failed to run nix search")?;

    if !status.success() {
        anyhow::bail!("nix search failed");
    }

    Ok(())
}

/// Details about one package in the current `nix profile`.
#[derive(Debug, Clone)]
pub struct NixProfileElement {
    pub name: String,
    pub attr_path: Option<String>,
    pub original_url: Option<String>,
    pub store_paths: Vec<String>,
}

/// Return the raw profile entries needed to check for available updates.
///
/// This supports both the Nix 2.24+ object format and the older array format.
pub fn list_nix_profile_elements() -> Result<Vec<NixProfileElement>> {
    let output = Command::new(nix_command())
        .args(["profile", "list", "--json"])
        .output()
        .context("Failed to run nix profile list")?;

    // A missing user profile is not an error for an update check.
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("does not exist") || stderr.trim().is_empty() {
            return Ok(Vec::new());
        }
        anyhow::bail!(
            "nix profile list failed: {}",
            stderr.lines().next().unwrap_or("unknown error").trim()
        );
    }

    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).context("Failed to parse nix profile JSON")?;
    let mut elements = parse_nix_profile_elements(&value);
    elements.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(elements)
}

fn parse_nix_profile_elements(value: &serde_json::Value) -> Vec<NixProfileElement> {
    let mut elements = Vec::new();

    if let Some(entries) = value.get("elements").and_then(|v| v.as_object()) {
        for (name, entry) in entries {
            elements.push(nix_profile_element(name.clone(), entry));
        }
        return elements;
    }

    if let Some(entries) = value.as_array() {
        for entry in entries {
            let name = entry
                .get("attrPath")
                .and_then(|v| v.as_str())
                .and_then(|path| path.rsplit('.').next())
                .or_else(|| entry.get("name").and_then(|v| v.as_str()))
                .unwrap_or("unknown")
                .to_string();
            elements.push(nix_profile_element(name, entry));
        }
    }

    elements
}

fn nix_profile_element(name: String, entry: &serde_json::Value) -> NixProfileElement {
    let mut attr_path = entry
        .get("attrPath")
        .and_then(|v| v.as_str())
        .map(|v| v.to_string());
    let mut original_url = entry
        .get("originalUrl")
        .and_then(|v| v.as_str())
        .map(|v| v.to_string());

    // Older nix profile JSON versions only expose `url` (for example
    // "flake:nixpkgs#hello"); use it when originalUrl/attrPath are missing.
    if original_url.is_none() {
        if let Some(url) = entry.get("url").and_then(|v| v.as_str()) {
            if let Some((base, fragment)) = url.split_once('#') {
                original_url = Some(base.to_string());
                if attr_path.is_none() && !fragment.is_empty() {
                    attr_path = Some(fragment.to_string());
                }
            }
        }
    }

    let store_paths = entry
        .get("storePaths")
        .and_then(|v| v.as_array())
        .map(|paths| {
            paths
                .iter()
                .filter_map(|path| path.as_str().map(|v| v.to_string()))
                .collect::<Vec<String>>()
        })
        .unwrap_or_default();

    NixProfileElement {
        name,
        attr_path,
        original_url,
        store_paths,
    }
}

/// Get the list of packages installed via nix profile
pub fn get_nix_profile_packages() -> Result<Vec<String>> {
    // Try JSON output first (nix 2.18+, format varies by version)
    let json_output = Command::new("nix")
        .args(["profile", "list", "--json"])
        .output();

    if let Ok(output) = json_output {
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);

            // Try parsing as a map first (nix 2.24+): {"elements": {"pkgname": {...}}, "version": 3}
            if let Ok(map) = serde_json::from_str::<serde_json::Value>(&stdout) {
                if let Some(elements) = map.get("elements").and_then(|e| e.as_object()) {
                    // New format: elements object keys are the package names directly!
                    let packages: Vec<String> = elements.keys().cloned().collect();
                    return Ok(packages);
                }
            }

            // Fall back to old array format (nix 2.18 - 2.23): [...]
            if let Ok(entries) = serde_json::from_str::<Vec<serde_json::Value>>(&stdout) {
                let mut packages = Vec::new();
                for entry in entries {
                    let name = entry
                        // 1. Try "attrPath" first (e.g., "legacyPackages.x86_64-linux.fastfetch")
                        .get("attrPath").and_then(|a| a.as_str())
                            .and_then(|p| p.rsplit('.').next())
                            .map(|s| s.to_string())
                        // 2. Fall back to "url" (e.g., "flake:nixpkgs#fastfetch")
                        .or_else(|| entry.get("url").and_then(|u| u.as_str())
                            .and_then(|u| u.rsplit('#').next())
                            .map(|s| s.to_string()))
                        // 3. Fall back to "name" field, stripping any version suffix
                        //    (e.g., "fastfetch-2.2.0" -> "fastfetch")
                        .or_else(|| entry.get("name").and_then(|n| n.as_str())
                            .map(|n| strip_nix_package_version(n)))
                        // 4. Fall back to extracting store path basename
                        .or_else(|| entry.get("storePaths")
                            .and_then(|s| s.as_array())
                            .and_then(|arr| arr.first())
                            .and_then(|v| v.as_str())
                            .and_then(|p| p.rsplit('/').next())
                            .map(|s| s.to_string()));

                    if let Some(name) = name {
                        packages.push(name);
                    }
                }
                return Ok(packages);
            }
        }
    }

    // Fallback: parse non-JSON output from older nix versions
    let output = Command::new("nix")
        .args(["profile", "list"])
        .output()
        .context("Failed to run nix profile list")?;

    if !output.status.success() {
        return Ok(Vec::new()); // nix profile not initialized or no packages
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut packages = Vec::new();

    for line in stdout.lines() {
        // Text format: "Name:               package-name"
        // Note: nix only outputs ANSI codes on TTY; piped output has plain text
        if line.starts_with("Name:") {
            let name = line.split(':').nth(1).unwrap_or("").trim();
            let cleaned = strip_nix_package_version(name);
            if !cleaned.is_empty() {
                packages.push(cleaned);
            }
        }
    }

    Ok(packages)
}

/// Strip version suffix from a nix package name
/// e.g., "fastfetch-2.2.0" -> "fastfetch",  "hello-2.12.1" -> "hello"
fn strip_nix_package_version(name: &str) -> String {
    let name = name.trim();
    if let Some(hyphen_pos) = name.rfind('-') {
        let suffix = &name[hyphen_pos + 1..];
        if suffix.starts_with(|c: char| c.is_ascii_digit()) {
            return name[..hyphen_pos].to_string();
        }
    }
    name.to_string()
}

/// Whether a declared nix package entry is a full installable (flake
/// reference, flake URL, path, or store path) instead of a bare nixpkgs
/// attribute name.
///
/// Flake references always carry either a `:`, a `#` fragment or a `/` path
/// separator, none of which can appear in a plain nixpkgs attribute.
pub fn is_nix_installable(pkg: &str) -> bool {
    let pkg = pkg.trim();
    pkg.contains(':')
        || pkg.contains('#')
        || pkg.contains('/')
        || pkg == "."
        || pkg == ".."
        || pkg.starts_with('~')
}

/// Turn a declared nix package entry into an installable for `nix profile add`.
///
/// Bare attribute names are resolved against nixpkgs (`nixpkgs#<attr>`), while
/// flake references (`git+file:///repo?ref=main#pkg`, `github:owner/repo#pkg`),
/// flake URLs and paths are passed through unchanged. `~` is expanded here
/// because nix itself performs no shell expansion.
pub fn nix_profile_installable(pkg: &str) -> String {
    let pkg = pkg.trim();
    if !is_nix_installable(pkg) {
        return format!("nixpkgs#{}", pkg);
    }
    if let Some(rest) = pkg.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME") {
            let home = home.to_string_lossy();
            return format!("{}/{}", home.trim_end_matches('/'), rest);
        }
    }
    pkg.to_string()
}

/// Profile element name a declared nix package entry produces.
///
/// `nix profile` keys elements by the last attribute of the installable, so
/// `git+file:///repo#kinetic-we` and a bare `kinetic-we` entry both resolve to
/// `kinetic-we`. Store paths and version-suffixed names are normalized too.
pub fn nix_profile_element_name(pkg: &str) -> String {
    let pkg = pkg.trim();
    let name = pkg.rsplit('#').next().unwrap_or(pkg);
    crate::nix_eval::types::extract_name_from_store_path(name)
}

#[allow(dead_code)]
/// Check if a nix package entry is already installed via nix profile
pub fn is_nix_profile_package_installed(pkg: &str) -> bool {
    let element = nix_profile_element_name(pkg);
    match get_nix_profile_packages() {
        Ok(packages) => packages
            .iter()
            .any(|p| nix_profile_element_name(p) == element),
        Err(_) => false,
    }
}

/// Install nix packages via nix profile (standalone, no home-manager)
pub fn nix_profile_install_packages(
    packages: &[ResolvedNixPackage],
    json: bool,
    allow_unfree: bool,
) -> Result<Vec<String>> {
    let mut installed = Vec::new();
    let mut failed = Vec::new();

    for pkg in packages {
        let installable = &pkg.profile_installable;
        if !json {
            println!("  {} Installing nix package: {}", "→".blue(), installable);
        }

        let mut command = Command::new("nix");
        command.arg("profile").arg("add");
        command.args(&pkg.profile_extra_args);
        if allow_unfree {
            command.arg("--impure");
            command.env("NIXPKGS_ALLOW_UNFREE", "1");
        }
        let status = command
            .arg(installable)
            .stdin(std::process::Stdio::inherit())
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit())
            .status()
            .context(format!("Failed to run nix profile add for {}", installable))?;

        if status.success() {
            installed.push(pkg.declared.clone());
            if !json {
                println!("  {} Installed {}", "✓".green(), installable);
            }
        } else {
            failed.push(pkg.declared.clone());
            if !json {
                println!("  {} Failed to install {}", "!".yellow(), installable);
            }
        }
    }

    if !failed.is_empty() {
        eprintln!("⚠ Some nix packages failed to install: {}", failed.join(", "));
    }

    Ok(installed)
}

/// Remove nix packages from nix profile
pub fn nix_profile_remove_packages(packages: &[&str], json: bool) -> Result<()> {
    for pkg in packages {
        if !json {
            println!("  {} Removing nix package: {}", "→".blue(), pkg);
        }

        let status = Command::new("nix")
            .args(["profile", "remove", pkg])
            .stdin(std::process::Stdio::inherit())
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit())
            .status()
            .context(format!("Failed to run nix profile remove for {}", pkg))?;

        if status.success() {
            if !json {
                println!("  {} Removed {}", "✓".green(), pkg);
            }
        } else {
            if !json {
                println!("  {} Failed to remove {}", "!".yellow(), pkg);
            }
        }
    }

    Ok(())
}

/// Upgrade all nix profile packages
pub fn nix_profile_upgrade(json: bool, allow_unfree: bool) -> Result<bool> {
    if !json {
        println!("  {} Upgrading nix profile packages...", "→".blue());
    }

    // Use --all to upgrade all packages in the profile (not just the default set)
    let mut command = Command::new("nix");
    command.args(["profile", "upgrade", "--all"]);
    if allow_unfree {
        command.arg("--impure");
        command.env("NIXPKGS_ALLOW_UNFREE", "1");
    }
    let status = command
        .stdin(std::process::Stdio::inherit())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::inherit())
        .status()
        .context("Failed to run nix profile upgrade")?;

    Ok(status.success())
}

/// Show nix/home-manager status
pub fn nix_status(paths: &ConfigPaths, config: &Config) -> Result<NixStatus> {
    let nix_installed = is_nix_installed();
    let nix_version = if nix_installed {
        Command::new(nix_command())
            .arg("--version")
            .output()
            .ok()
            .and_then(|out| String::from_utf8(out.stdout).ok())
            .map(|s| s.trim().to_string())
    } else {
        None
    };

    let daemon_running = is_nix_daemon_running();
    let hm_installed = is_home_manager_installed();
    let hm_version = if hm_installed {
        Command::new(home_manager_command())
            .arg("--version")
            .output()
            .ok()
            .and_then(|out| String::from_utf8(out.stdout).ok())
            .map(|s| s.trim().to_string())
    } else {
        None
    };

    let hm_dir = paths.home_manager_dir();
    let per_host = use_per_host_structure(paths);
    let home_nix_exists = hm_dir.join("home.nix").exists();
    let flake_nix_exists = hm_dir.join("flake.nix").exists();
    let file_exists = |p: std::path::PathBuf| p.exists();
    let current_dcli_exists = if per_host {
        file_exists(home_manager_host_dir(paths, &config.host).join("dcli-packages.nix"))
    } else {
        file_exists(hm_dir.join("dcli-packages.nix"))
    };

    Ok(NixStatus {
        nix_installed,
        nix_version,
        daemon_running,
        hm_installed,
        hm_version,
        home_nix_exists,
        dcli_packages_exists: current_dcli_exists,
        flake_enabled: config.nix.flake_enabled,
        flake_nix_exists,
        per_host_structure: per_host,
    })
}

#[derive(Debug)]
#[allow(dead_code)]
pub struct NixStatus {
    pub nix_installed: bool,
    pub nix_version: Option<String>,
    pub daemon_running: bool,
    pub hm_installed: bool,
    pub hm_version: Option<String>,
    pub home_nix_exists: bool,
    pub dcli_packages_exists: bool,
    pub flake_enabled: bool,
    pub flake_nix_exists: bool,
    pub per_host_structure: bool,
}

/// Migrate existing home-manager config to dcli management
pub fn migrate_existing_hm(paths: &ConfigPaths) -> Result<bool> {
    let old_hm_dir = dirs::home_dir()
        .map(|h| h.join(".config/home-manager"))
        .unwrap_or_default();
    let old_home_nix = old_hm_dir.join("home.nix");

    if !old_home_nix.exists() {
        return Ok(false);
    }

    println!();
    println!(
        "{} Existing home-manager config found at ~/.config/home-manager/home.nix",
        "→".blue()
    );
    print!("Migrate it to dcli management? [Y/n] ");
    io::stdout().flush()?;

    let mut input = String::new();
    io::stdin().read_line(&mut input)?;
    let choice = input.trim().to_lowercase();

    if choice == "n" {
        return Ok(false);
    }

    // Create dcli home-manager directory
    std::fs::create_dir_all(paths.home_manager_dir())
        .context("Failed to create home-manager directory")?;

    // Copy existing home.nix
    let new_home_nix = paths.home_manager_dir().join("home.nix");
    std::fs::copy(&old_home_nix, &new_home_nix)
        .context("Failed to copy home.nix")?;

    println!("  {} Copied home.nix to {}", "✓".green(), new_home_nix.display());

    // Create empty dcli-packages.nix
    let dcli_packages = paths.home_manager_dir().join("dcli-packages.nix");
    generate_dcli_packages_nix(&[], &dcli_packages)?;
    println!("  {} Created {}", "✓".green(), dcli_packages.display());

    // Add imports to migrated home.nix if not already present
    let content = std::fs::read_to_string(&new_home_nix)?;
    if !content.contains("dcli-packages.nix") {
        let updated = content.replacen(
            "{ config, pkgs, ... }:\n{",
            "{ config, pkgs, ... }:\n{\n  imports = [\n    ./dcli-packages.nix\n  ];\n",
            1,
        );
        std::fs::write(&new_home_nix, updated)?;
        println!("  {} Added dcli-packages.nix import to home.nix", "✓".green());
    }

    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bare_attrs_resolve_against_nixpkgs() {
        assert_eq!(nix_profile_installable("helix"), "nixpkgs#helix");
        assert_eq!(
            nix_profile_installable("python3Packages.black"),
            "nixpkgs#python3Packages.black"
        );
        assert_eq!(nix_profile_installable("  btop  "), "nixpkgs#btop");
    }

    #[test]
    fn flake_refs_pass_through_unchanged() {
        let git = "git+file:///home/me/src/kineticwe?ref=kineticwe-2.0#kinetic-we";
        assert_eq!(nix_profile_installable(git), git);
        assert_eq!(
            nix_profile_installable("github:owner/repo#pkg"),
            "github:owner/repo#pkg"
        );
        assert_eq!(
            nix_profile_installable("path:/home/me/src/flake#pkg"),
            "path:/home/me/src/flake#pkg"
        );
        assert_eq!(
            nix_profile_installable("/home/me/src/flake#pkg"),
            "/home/me/src/flake#pkg"
        );
        assert_eq!(nix_profile_installable("./flake#pkg"), "./flake#pkg");
        assert_eq!(nix_profile_installable("."), ".");
        assert_eq!(nix_profile_installable("nixpkgs#hello"), "nixpkgs#hello");
    }

    #[test]
    fn profile_element_names_match_installables() {
        assert_eq!(
            nix_profile_element_name("git+file:///repo?ref=main#kinetic-we"),
            "kinetic-we"
        );
        assert_eq!(nix_profile_element_name("kinetic-we"), "kinetic-we");
        assert_eq!(
            nix_profile_element_name("nixpkgs#python3Packages.black"),
            "python3Packages.black"
        );
        assert_eq!(
            nix_profile_element_name("/nix/store/0123456789abcdef0123456789abcdef-kinetic-we-1.0"),
            "kinetic-we"
        );
    }

    fn helium_input() -> NixFlakeInput {
        NixFlakeInput {
            url: "github:amaanq/helium-flake".to_string(),
            r#ref: None,
            rev: Some("abc123".to_string()),
            follows: BTreeMap::from([("nixpkgs".to_string(), "nixpkgs".to_string())]),
            nixos_module: false,
        }
    }

    #[test]
    fn resolves_named_flake_input_for_both_modes() {
        let flakes = BTreeMap::from([("helium".to_string(), helium_input())]);
        let spec = resolve_nix_package(&flakes, "helium#default").unwrap();

        assert_eq!(
            spec.profile_installable,
            "github:amaanq/helium-flake?rev=abc123#default"
        );
        assert_eq!(
            spec.home_manager_expression.as_deref(),
            Some("inputs.helium.packages.${pkgs.stdenv.hostPlatform.system}.default")
        );
        assert_eq!(
            spec.profile_extra_args,
            vec![
                "--override-input".to_string(),
                "nixpkgs".to_string(),
                "nixpkgs".to_string()
            ]
        );
        assert_eq!(
            spec.profile_url.as_deref(),
            Some("github:amaanq/helium-flake?rev=abc123")
        );
        assert_eq!(spec.profile_attr.as_deref(), Some("default"));
        assert_eq!(spec.flake_input.as_deref(), Some("helium"));
    }

    #[test]
    fn bare_declared_input_means_default_package() {
        let flakes = BTreeMap::from([("helium".to_string(), helium_input())]);
        let spec = resolve_nix_package(&flakes, "helium").unwrap();
        assert_eq!(spec.profile_attr.as_deref(), Some("default"));
    }

    #[test]
    fn explicit_flake_output_path_is_preserved() {
        let flakes = BTreeMap::from([("helium".to_string(), helium_input())]);
        let spec =
            resolve_nix_package(&flakes, "helium#packages.x86_64-linux.helium").unwrap();

        assert_eq!(
            spec.profile_installable,
            "github:amaanq/helium-flake?rev=abc123#packages.x86_64-linux.helium"
        );
        assert_eq!(
            spec.home_manager_expression.as_deref(),
            Some("inputs.helium.packages.x86_64-linux.helium")
        );
        assert_eq!(spec.element_name, "helium");
    }

    #[test]
    fn full_flake_urls_pass_through_in_profile_mode() {
        let spec = resolve_nix_package(&BTreeMap::new(), "github:owner/repo#pkg").unwrap();
        assert_eq!(spec.profile_installable, "github:owner/repo#pkg");
        assert!(spec.home_manager_expression.is_none());
        assert!(spec.flake_input.is_none());
    }

    #[test]
    fn profile_elements_match_flake_urls_and_attrs() {
        let flakes = BTreeMap::from([("helium".to_string(), helium_input())]);
        let spec = resolve_nix_package(&flakes, "helium#default").unwrap();
        let element = NixProfileElement {
            name: "default".to_string(),
            attr_path: Some("packages.x86_64-linux.default".to_string()),
            original_url: Some("github:amaanq/helium-flake".to_string()),
            store_paths: Vec::new(),
        };

        assert!(profile_element_matches(&element, &spec));
    }

    #[test]
    fn changed_flake_revision_is_not_considered_installed() {
        let flakes = BTreeMap::from([("helium".to_string(), helium_input())]);
        let spec = resolve_nix_package(&flakes, "helium#default").unwrap();
        let element = NixProfileElement {
            name: "default".to_string(),
            attr_path: Some("packages.x86_64-linux.default".to_string()),
            original_url: Some("github:amaanq/helium-flake?rev=older".to_string()),
            store_paths: Vec::new(),
        };

        assert!(!profile_element_matches(&element, &spec));
        assert!(profile_element_is_same_source(&element, &spec));
    }

    #[test]
    fn renders_flake_input_block_lines() {
        let lines = flake_input_lines("helium", &helium_input());
        assert_eq!(
            lines,
            vec![
                "  helium.url = \"github:amaanq/helium-flake?rev=abc123\";".to_string(),
                "  helium.inputs.nixpkgs.follows = \"nixpkgs\";".to_string(),
            ]
        );
    }

    #[test]
    fn quotes_non_identifier_attr_names() {
        assert_eq!(nix_attr_name("helium"), "helium");
        assert_eq!(nix_attr_name("foo.bar"), "\"foo.bar\"");
        assert_eq!(
            escape_nix_string("hello ${name}"),
            "hello \\${name}"
        );
    }
}
