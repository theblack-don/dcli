use anyhow::{bail, Context, Result};
use colored::*;
use serde::Serialize;
use serde_json::Value;
use std::process::Command;

use crate::backend::{PackageUpdate, PkgBackend};
use crate::config::{Config, ConfigPaths, FlatpakScope};

/// One section of the update check report.
#[derive(Debug, Clone, Serialize)]
pub struct UpdateSection {
    pub label: String,
    pub updates: Vec<PackageUpdate>,
    pub warnings: Vec<String>,
    pub notes: Vec<String>,
}

impl UpdateSection {
    fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            updates: Vec::new(),
            warnings: Vec::new(),
            notes: Vec::new(),
        }
    }
}

/// Complete update check result.
#[derive(Debug, Clone, Serialize)]
pub struct UpdateCheckReport {
    pub package_manager: UpdateSection,
    pub flatpak: UpdateSection,
    pub nix: UpdateSection,
}

impl UpdateCheckReport {
    pub fn total_updates(&self) -> usize {
        self.package_manager.updates.len()
            + self.flatpak.updates.len()
            + self.nix.updates.len()
    }

    fn has_warnings(&self) -> bool {
        !self.package_manager.warnings.is_empty()
            || !self.flatpak.warnings.is_empty()
            || !self.nix.warnings.is_empty()
    }
}

/// Collect available updates from the native package manager, Flatpak, and Nix.
pub fn collect(paths: &ConfigPaths, config: &Config, backend: &dyn PkgBackend) -> UpdateCheckReport {
    UpdateCheckReport {
        package_manager: check_package_manager(backend),
        flatpak: check_flatpak(config),
        nix: check_nix(paths, config),
    }
}

/// Print the report as human-readable text or JSON.
pub fn print_report(report: &UpdateCheckReport, json: bool) -> Result<()> {
    if json {
        #[derive(Serialize)]
        struct JsonReport<'a> {
            package_manager: &'a UpdateSection,
            flatpak: &'a UpdateSection,
            nix: &'a UpdateSection,
            total_updates: usize,
        }

        let output = JsonReport {
            package_manager: &report.package_manager,
            flatpak: &report.flatpak,
            nix: &report.nix,
            total_updates: report.total_updates(),
        };
        println!("{}", serde_json::to_string_pretty(&output)?);
        return Ok(());
    }

    println!();
    println!("{}", "=== Update Check ===".blue().bold());

    print_section(&report.package_manager);
    print_section(&report.flatpak);
    print_section(&report.nix);

    println!();
    let total = report.total_updates();
    if total == 0 {
        if report.has_warnings() {
            println!(
                "{}",
                "⚠ No updates found in the sources that could be checked".yellow()
            );
        } else {
            println!("{}", "✓ No updates found".green());
        }
    } else {
        println!(
            "{}",
            format!(
                "Total: {} update{} available",
                total,
                if total == 1 { "" } else { "s" }
            )
            .yellow()
            .bold()
        );
    }

    Ok(())
}

fn print_section(section: &UpdateSection) {
    println!();
    println!("{}:", section.label.as_str().cyan().bold());

    if section.updates.is_empty() {
        if !section.warnings.is_empty() {
            println!("  {}", "check incomplete".yellow());
        } else {
            println!("  {}", "no updates found".dimmed());
        }
    } else {
        let width = section
            .updates
            .iter()
            .map(|update| update.name.len())
            .max()
            .unwrap_or(0)
            .min(48);

        for update in &section.updates {
            let version = match (&update.current, &update.available) {
                (Some(current), Some(available)) => format!("{} -> {}", current, available),
                (None, Some(available)) => format!("-> {}", available),
                (Some(current), None) => current.clone(),
                (None, None) => String::new(),
            };
            if version.is_empty() {
                println!("  {}", update.name);
            } else {
                println!("  {:<width$}  {}", update.name, version, width = width);
            }
        }
    }

    for warning in &section.warnings {
        println!("  {} {}", "!".yellow(), warning.as_str().yellow());
    }
    for note in &section.notes {
        println!("  {} {}", "→".blue(), note.as_str().dimmed());
    }
}

fn check_package_manager(backend: &dyn PkgBackend) -> UpdateSection {
    let label = if backend.name() == "pacman" {
        "Package manager (pacman/AUR)".to_string()
    } else {
        format!("Package manager ({})", backend.name())
    };
    let mut section = UpdateSection::new(label);

    match backend.check_updates() {
        Ok(updates) => section.updates = updates,
        Err(error) => section
            .warnings
            .push(format!("Update check failed: {}", error)),
    }

    if backend.name() == "pacman" && which::which("checkupdates").is_err() {
        section.notes.push(
            "checkupdates not found; using the cached pacman database. Install pacman-contrib for a fresh check."
                .to_string(),
        );
    }

    if backend.name() == "apt" {
        section.notes.push(
            "Using cached apt package lists; run `sudo apt update` first for the freshest results."
                .to_string(),
        );
    }

    section
}

fn check_flatpak(config: &Config) -> UpdateSection {
    let (scope, scope_name) = match config.flatpak_scope {
        FlatpakScope::User => ("--user", "user"),
        FlatpakScope::System => ("--system", "system"),
    };
    let mut section = UpdateSection::new(format!("Flatpak ({})", scope_name));

    if which::which("flatpak").is_err() {
        section
            .notes
            .push("Skipped: Flatpak is not installed.".to_string());
        return section;
    }

    match crate::package::check_flatpak_updates(scope) {
        Ok(updates) => section.updates = updates,
        Err(error) => section
            .warnings
            .push(format!("Flatpak update check failed: {}", error)),
    }

    section
}

fn check_nix(paths: &ConfigPaths, config: &Config) -> UpdateSection {
    let mut section = UpdateSection::new("Nix");

    if !config.nix.enabled {
        section.label = "Nix (disabled)".to_string();
        section
            .notes
            .push("Skipped: Nix integration is disabled in the host config.".to_string());
        return section;
    }

    if !crate::nix::is_nix_installed() {
        section
            .warnings
            .push("Nix is not installed. Run `dcli nix install` first.".to_string());
        return section;
    }

    if config.nix.home_manager_enabled {
        section.label = "Nix (Home Manager)".to_string();

        if !crate::nix::is_home_manager_installed() {
            section
                .warnings
                .push("Home Manager is not installed. Run `dcli nix install` first.".to_string());
            return section;
        }

        if config.nix.flake_enabled {
            check_home_manager_flake(paths, &mut section);
        } else {
            section.notes.push(
                "Skipped: Home Manager is using channels; channel updates cannot be previewed without running `nix-channel --update`."
                    .to_string(),
            );
        }
        return section;
    }

    if config.nix.nix_profile_enabled {
        section.label = "Nix (nix profile)".to_string();
        check_nix_profile(&mut section);
        return section;
    }

    section.notes.push(
        "Skipped: Nix is enabled but no package mode is selected. Set nix_profile_enabled or home_manager_enabled."
            .to_string(),
    );
    section
}

fn check_nix_profile(section: &mut UpdateSection) {
    let elements = match crate::nix::list_nix_profile_elements() {
        Ok(elements) => elements,
        Err(error) => {
            section
                .warnings
                .push(format!("Could not read the nix profile: {}", error));
            return;
        }
    };

    if elements.is_empty() {
        section
            .notes
            .push("No packages are installed in the nix profile.".to_string());
        return;
    }

    for element in elements {
        match check_nix_profile_element(&element) {
            Ok(Some(update)) => section.updates.push(update),
            Ok(None) => {}
            Err(error) => section
                .warnings
                .push(format!("{}: {}", element.name, error)),
        }
    }

    if section.updates.is_empty() && section.warnings.is_empty() {
        section
            .notes
            .push("All nix profile packages are up to date.".to_string());
    }
}

fn check_nix_profile_element(
    element: &crate::nix::NixProfileElement,
) -> Result<Option<PackageUpdate>> {
    let Some(attr_path) = element.attr_path.as_deref() else {
        bail!("profile entry has no attrPath");
    };
    let Some(original_url) = element.original_url.as_deref() else {
        bail!("profile entry has no original flake URL");
    };

    let expression = format!("{}#{}.outPath", original_url, attr_path);
    let output = Command::new(crate::nix::nix_command())
        .args(["eval", "--json", expression.as_str()])
        .output()
        .with_context(|| format!("failed to evaluate latest {}", expression))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!(
            "latest evaluation failed: {}",
            stderr.lines().next().unwrap_or("unknown error").trim()
        );
    }

    let latest_path: String =
        serde_json::from_slice(&output.stdout).context("invalid outPath from nix eval")?;

    if element.store_paths.iter().any(|path| path == &latest_path) {
        return Ok(None);
    }

    let installed_path = element
        .store_paths
        .iter()
        .find(|path| {
            !path.ends_with("-man") && !path.ends_with("-dev") && !path.ends_with("-doc")
        })
        .or_else(|| element.store_paths.first());

    let current = installed_path
        .map(|path| crate::nix_eval::types::extract_name_from_store_path(path.as_str()));
    let available = Some(crate::nix_eval::types::extract_name_from_store_path(
        &latest_path,
    ));

    Ok(Some(PackageUpdate {
        name: element.name.clone(),
        current,
        available,
    }))
}

fn check_home_manager_flake(paths: &ConfigPaths, section: &mut UpdateSection) {
    let lock_path = paths.home_manager_dir().join("flake.lock");
    let content = match std::fs::read_to_string(&lock_path) {
        Ok(content) => content,
        Err(error) => {
            section.warnings.push(format!(
                "Could not read {}: {}",
                lock_path.display(),
                error
            ));
            return;
        }
    };

    let lock: Value = match serde_json::from_str(&content) {
        Ok(value) => value,
        Err(error) => {
            section
                .warnings
                .push(format!("Could not parse {}: {}", lock_path.display(), error));
            return;
        }
    };

    let Some(nodes) = lock.get("nodes").and_then(|value| value.as_object()) else {
        section
            .warnings
            .push("flake.lock has no nodes; cannot check inputs.".to_string());
        return;
    };
    let Some(root_inputs) = nodes
        .get("root")
        .and_then(|root| root.get("inputs"))
        .and_then(|inputs| inputs.as_object())
    else {
        section
            .notes
            .push("flake.lock has no root inputs to check.".to_string());
        return;
    };

    let mut inputs: Vec<_> = root_inputs.iter().collect();
    inputs.sort_by(|left, right| left.0.as_str().cmp(right.0.as_str()));

    for (input_name, node_name) in inputs {
        let Some(node_name) = node_name.as_str() else {
            continue;
        };
        let Some(node) = nodes.get(node_name) else {
            continue;
        };
        let Some(locked) = node.get("locked") else {
            continue;
        };
        let Some(current_rev) = revision_from_json(locked) else {
            continue;
        };
        let Some(original) = node.get("original") else {
            continue;
        };
        let Some(url) = flake_input_url(original) else {
            continue;
        };

        let output = Command::new(crate::nix::nix_command())
            .args(["flake", "metadata", "--json", url.as_str()])
            .output()
            .with_context(|| format!("failed to query {}", url));

        let latest_rev = match output {
            Ok(output) if output.status.success() => {
                serde_json::from_slice::<Value>(&output.stdout)
                    .ok()
                    .and_then(|value| {
                        value
                            .get("revision")
                            .and_then(|v| v.as_str())
                            .map(|v| v.to_string())
                            .or_else(|| value.get("locked").and_then(revision_from_json))
                    })
            }
            Ok(output) => {
                section.warnings.push(format!(
                    "{}: nix flake metadata failed: {}",
                    input_name,
                    String::from_utf8_lossy(&output.stderr)
                        .lines()
                        .next()
                        .unwrap_or("unknown error")
                        .trim()
                ));
                None
            }
            Err(error) => {
                section
                    .warnings
                    .push(format!("{}: {}", input_name, error));
                None
            }
        };

        let Some(latest_rev) = latest_rev else {
            continue;
        };

        if latest_rev != current_rev {
            section.updates.push(PackageUpdate {
                name: input_name.to_string(),
                current: Some(short_revision(&current_rev)),
                available: Some(short_revision(&latest_rev)),
            });
        }
    }

    if section.updates.is_empty() && section.warnings.is_empty() {
        section
            .notes
            .push("All Home Manager flake inputs are up to date.".to_string());
    }
    section.notes.push(
        "Only flake input updates are shown; Home Manager applies package changes during switch."
            .to_string(),
    );
}

fn revision_from_json(value: &Value) -> Option<String> {
    value
        .get("rev")
        .and_then(|v| v.as_str())
        .map(|v| v.to_string())
}

fn short_revision(revision: &str) -> String {
    let short: String = revision.chars().take(12).collect();
    if revision.chars().count() > 12 {
        format!("{}…", short)
    } else {
        short
    }
}

fn flake_input_url(original: &Value) -> Option<String> {
    let input_type = original
        .get("type")
        .and_then(|value| value.as_str())
        .unwrap_or("");

    if let Some(url) = original.get("url").and_then(|value| value.as_str()) {
        if input_type == "git" {
            let mut url = if url.starts_with("git+") {
                url.to_string()
            } else {
                format!("git+{}", url)
            };
            if let Some(reference) = original.get("ref").and_then(|value| value.as_str()) {
                url.push_str("?ref=");
                url.push_str(reference);
            } else if let Some(revision) = original.get("rev").and_then(|value| value.as_str()) {
                url.push_str("?rev=");
                url.push_str(revision);
            }
            return Some(url);
        }
        return Some(url.to_string());
    }

    match input_type {
        "github" | "gitlab" => {
            let owner = original.get("owner").and_then(|value| value.as_str())?;
            let repo = original.get("repo").and_then(|value| value.as_str())?;
            let mut url = format!("{}:{}/{}", input_type, owner, repo);
            if let Some(reference) = original.get("ref").and_then(|value| value.as_str()) {
                url.push('/');
                url.push_str(reference);
            } else if let Some(revision) = original.get("rev").and_then(|value| value.as_str()) {
                url.push('/');
                url.push_str(revision);
            }
            Some(url)
        }
        "indirect" => original
            .get("id")
            .and_then(|value| value.as_str())
            .map(|id| format!("flake:{}", id)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_github_input_url() {
        let original = serde_json::json!({
            "type": "github",
            "owner": "nixos",
            "repo": "nixpkgs",
            "ref": "nixos-unstable"
        });
        assert_eq!(
            flake_input_url(&original).as_deref(),
            Some("github:nixos/nixpkgs/nixos-unstable")
        );
    }

    #[test]
    fn builds_indirect_input_url() {
        let original = serde_json::json!({"type": "indirect", "id": "nixpkgs"});
        assert_eq!(flake_input_url(&original).as_deref(), Some("flake:nixpkgs"));
    }

    #[test]
    fn shortens_revisions() {
        assert_eq!(short_revision("1234567890abcdef"), "1234567890ab…");
    }
}
