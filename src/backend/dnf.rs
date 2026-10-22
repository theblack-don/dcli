use anyhow::{Context, Result};
use std::collections::HashMap;
use std::process::Command;

use super::{PackageUpdate, PkgBackend};

/// DNF backend for Fedora/RHEL-based distros
pub struct DnfBackend;

impl DnfBackend {
    pub fn new() -> Self {
        Self
    }
}

impl PkgBackend for DnfBackend {
    fn install_packages_batch(&self, packages: &[&str]) -> Result<bool> {
        let status = Command::new("sudo")
            .arg("dnf")
            .arg("install")
            .arg("-y")
            .args(packages)
            .stdin(std::process::Stdio::inherit())
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit())
            .status()
            .context("Failed to install packages")?;

        Ok(status.success())
    }

    fn install_interactive(&self, package: &str) -> Result<bool> {
        let status = Command::new("sudo")
            .args(["dnf", "install", package])
            .stdin(std::process::Stdio::inherit())
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit())
            .status()
            .context(format!("Failed to install package: {}", package))?;

        Ok(status.success())
    }

    fn remove_packages_batch(&self, packages: &[&str]) -> Result<bool> {
        let status = Command::new("sudo")
            .arg("dnf")
            .arg("remove")
            .arg("-y")
            .args(packages)
            .stdin(std::process::Stdio::inherit())
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit())
            .status()
            .context("Failed to remove packages")?;

        Ok(status.success())
    }

    fn remove_interactive(&self, package: &str) -> Result<bool> {
        let status = Command::new("sudo")
            .args(["dnf", "remove", package])
            .stdin(std::process::Stdio::inherit())
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit())
            .status()
            .context(format!("Failed to remove package: {}", package))?;

        Ok(status.success())
    }

    fn refresh_db(&self) -> Result<()> {
        let status = Command::new("sudo")
            .args(["dnf", "makecache"])
            .stdin(std::process::Stdio::inherit())
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit())
            .status()
            .context("Failed to refresh package database")?;

        if !status.success() {
            anyhow::bail!("Package database refresh failed");
        }

        Ok(())
    }

    fn enable_copr_repos(&self, repos: &[&str]) -> Result<()> {
        for repo in repos {
            let repo = repo.trim();
            if repo.is_empty() {
                continue;
            }

            let status = Command::new("sudo")
                .args(["dnf", "-y", "copr", "enable", repo])
                .stdin(std::process::Stdio::inherit())
                .stdout(std::process::Stdio::inherit())
                .stderr(std::process::Stdio::inherit())
                .status()
                .with_context(|| format!("Failed to enable COPR repository: {}", repo))?;

            if !status.success() {
                anyhow::bail!(
                    "Failed to enable COPR repository '{}' (exit code: {})",
                    repo,
                    status.code().unwrap_or(-1)
                );
            }
        }

        Ok(())
    }

    fn system_update(&self, _devel: bool) -> Result<bool> {
        let upgrade_status = Command::new("sudo")
            .args(["dnf", "upgrade", "--refresh", "-y"])
            .stdin(std::process::Stdio::inherit())
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit())
            .status()
            .context("Failed to run dnf upgrade")?;

        Ok(upgrade_status.success())
    }

    fn check_updates(&self) -> Result<Vec<PackageUpdate>> {
        let installed = self.get_installed_packages().unwrap_or_default();

        // dnf5 supports JSON output; dnf4 does not, so fall back to parsing the
        // human-readable check-update table.
        if let Ok(output) = Command::new("dnf")
            .args(["-q", "check-update", "--refresh", "--json"])
            .output()
        {
            let stdout = String::from_utf8_lossy(&output.stdout);
            if output.status.success() || output.status.code() == Some(100) {
                if stdout.trim_start().starts_with('{') {
                    if let Some(updates) = parse_dnf_json(&stdout, &installed) {
                        return Ok(updates);
                    }
                }
            }
        }

        let output = Command::new("dnf")
            .args(["-q", "check-update", "--refresh"])
            .output()
            .context("Failed to run dnf check-update")?;

        if !output.status.success()
            && output.status.code() != Some(100)
            && output.stdout.is_empty()
        {
            anyhow::bail!(
                "dnf check-update failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            );
        }

        Ok(parse_dnf_text(
            &String::from_utf8_lossy(&output.stdout),
            &installed,
        ))
    }

    fn get_installed_packages(&self) -> Result<HashMap<String, String>> {
        let output = Command::new("rpm")
            .args(["-qa", "--qf", "%{NAME} %{VERSION}\n"])
            .output()
            .context("Failed to run rpm -qa")?;

        if !output.status.success() {
            anyhow::bail!("rpm -qa failed");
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

    fn get_explicit_packages(&self) -> Result<Vec<String>> {
        let output = Command::new("dnf")
            .args(["repoquery", "--userinstalled", "--qf", "%{name}\n"])
            .output()
            .context("Failed to run dnf repoquery --userinstalled")?;

        if !output.status.success() {
            anyhow::bail!("dnf repoquery --userinstalled failed");
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let packages = stdout
            .lines()
            .map(|line| line.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        Ok(packages)
    }

    fn get_all_packages(&self) -> Result<Vec<String>> {
        let output = Command::new("rpm")
            .args(["-qa", "--qf", "%{NAME}\n"])
            .output()
            .context("Failed to run rpm -qa")?;

        if !output.status.success() {
            anyhow::bail!("rpm -qa failed");
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        Ok(stdout.lines().map(|s| s.to_string()).collect())
    }

    fn is_installed(&self, package: &str) -> bool {
        Command::new("rpm")
            .args(["-q", package])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    fn get_package_version(&self, package: &str) -> Result<Option<String>> {
        let output = Command::new("rpm")
            .args(["-q", "--qf", "%{VERSION}", package])
            .output();

        match output {
            Ok(out) if out.status.success() => {
                let version = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if version.is_empty() {
                    Ok(None)
                } else {
                    Ok(Some(version))
                }
            }
            _ => Ok(None),
        }
    }

    fn is_available(&self, package: &str) -> bool {
        Command::new("dnf")
            .args(["info", package])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    fn check_package_exists(&self, package: &str) -> bool {
        self.is_available(package)
    }

    fn list_available_packages(&self) -> Result<Vec<String>> {
        let output = Command::new("dnf")
            .args(["list", "available"])
            .output()
            .context("Failed to list available packages")?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut packages = Vec::new();

        for line in stdout.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with("Available Packages") {
                continue;
            }
            let parts: Vec<&str> = trimmed.split_whitespace().collect();
            if !parts.is_empty() {
                packages.push(parts[0].to_string());
            }
        }

        Ok(packages)
    }

    fn package_info_command(&self) -> &str {
        "dnf"
    }

    fn compare_versions(&self, v1: &str, v2: &str) -> i32 {
        if v1 == v2 {
            0
        } else if v1 < v2 {
            -1
        } else {
            1
        }
    }

    fn name(&self) -> &str {
        "dnf"
    }
}

fn package_base_name(name_and_arch: &str) -> &str {
    name_and_arch
        .rsplit_once('.')
        .map(|(name, _)| name)
        .unwrap_or(name_and_arch)
}

fn parse_dnf_json(
    text: &str,
    installed: &HashMap<String, String>,
) -> Option<Vec<PackageUpdate>> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let upgrades = value.get("upgrades")?.as_array()?;

    let mut updates = Vec::new();
    for upgrade in upgrades {
        let Some(name) = upgrade.get("name").and_then(|v| v.as_str()) else {
            continue;
        };
        let arch = upgrade.get("arch").and_then(|v| v.as_str()).unwrap_or("");
        let available = upgrade.get("evr").and_then(|v| v.as_str());
        let display_name = if arch.is_empty() {
            name.to_string()
        } else {
            format!("{}.{}", name, arch)
        };
        updates.push(PackageUpdate {
            name: display_name,
            current: installed.get(name).cloned(),
            available: available.map(|v| v.to_string()),
        });
    }

    Some(updates)
}

fn parse_dnf_text(text: &str, installed: &HashMap<String, String>) -> Vec<PackageUpdate> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty()
                || line.starts_with("Upgrades")
                || line.starts_with("Name")
                || line.starts_with("Obsoleting")
                || line.starts_with("Last metadata")
                || line.starts_with("Nothing to do")
                || line.starts_with("Dependencies resolved")
                || line.starts_with("Complete!")
                || line.starts_with("Security:")
                || line.starts_with("Bugfix:")
                || line.starts_with("Enhancement:")
                || line.starts_with("Newpackage:")
                || line.contains('|')
                || line.contains('%')
            {
                return None;
            }

            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() < 3 || parts[0].ends_with(':') {
                return None;
            }

            let name_and_arch = parts[0];
            let available = parts[1];
            let base = package_base_name(name_and_arch);

            Some(PackageUpdate {
                name: name_and_arch.to_string(),
                current: installed.get(base).cloned(),
                available: Some(available.to_string()),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn parses_dnf_json_updates() {
        let mut installed = HashMap::new();
        installed.insert("less".to_string(), "709".to_string());
        let updates = parse_dnf_json(
            r#"{"upgrades":[{"name":"less","arch":"x86_64","evr":"710-1.fc44","repository":"updates"}]}"#,
            &installed,
        )
        .unwrap();
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].name, "less.x86_64");
        assert_eq!(updates[0].current.as_deref(), Some("709"));
        assert_eq!(updates[0].available.as_deref(), Some("710-1.fc44"));
    }

    #[test]
    fn parses_dnf_text_updates() {
        let updates = parse_dnf_text(
            "Upgrades\n\
             less.x86_64   710-1.fc44   updates\n\
             ghostscript.x86_64   10.06.0-3.fc44   updates\n",
            &HashMap::new(),
        );
        assert_eq!(updates.len(), 2);
        assert_eq!(updates[0].name, "less.x86_64");
        assert_eq!(updates[0].available.as_deref(), Some("710-1.fc44"));
    }
}
