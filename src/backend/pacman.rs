use anyhow::{Context, Result};
use std::collections::{HashMap, HashSet};
use std::process::Command;

use super::{PackageUpdate, PkgBackend};

/// Pacman/AUR helper backend for Arch-based distros
pub struct PacmanBackend {
    aur_helper: String,
}

impl PacmanBackend {
    pub fn new(aur_helper: String) -> Self {
        Self { aur_helper }
    }
}

impl PkgBackend for PacmanBackend {
    fn install_packages_batch(&self, packages: &[&str]) -> Result<bool> {
        let status = Command::new(&self.aur_helper)
            .args(&["-S", "--needed", "--noconfirm"])
            .args(packages)
            .stdin(std::process::Stdio::inherit())
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit())
            .status()
            .context("Failed to install packages")?;

        Ok(status.success())
    }

    fn install_interactive(&self, package: &str) -> Result<bool> {
        let status = Command::new(&self.aur_helper)
            .args(["-S", package])
            .stdin(std::process::Stdio::inherit())
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit())
            .status()
            .context(format!("Failed to install package: {}", package))?;

        Ok(status.success())
    }

    fn remove_packages_batch(&self, packages: &[&str]) -> Result<bool> {
        let status = Command::new(&self.aur_helper)
            .args(&["-R", "--noconfirm"])
            .args(packages)
            .stdin(std::process::Stdio::inherit())
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit())
            .status()
            .context("Failed to remove packages")?;

        Ok(status.success())
    }

    fn remove_interactive(&self, package: &str) -> Result<bool> {
        let status = Command::new(&self.aur_helper)
            .args(["-R", package])
            .stdin(std::process::Stdio::inherit())
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit())
            .status()
            .context(format!("Failed to remove package: {}", package))?;

        Ok(status.success())
    }

    fn refresh_db(&self) -> Result<()> {
        let status = Command::new("sudo")
            .args(["pacman", "-Sy"])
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

    fn system_update(&self, devel: bool) -> Result<bool> {
        let mut args = vec!["-Syu"];
        if devel {
            args.push("--devel");
        }

        let status = Command::new(&self.aur_helper)
            .args(&args)
            .stdin(std::process::Stdio::inherit())
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit())
            .status()
            .context(format!(
                "Failed to run {} {}",
                self.aur_helper,
                args.join(" ")
            ))?;

        Ok(status.success())
    }

    fn check_updates(&self) -> Result<Vec<PackageUpdate>> {
        let mut updates = Vec::new();
        let mut seen = HashSet::new();

        // `checkupdates` from pacman-contrib checks against a temporary sync
        // database and is the safest read-only option. Without it, fall back to
        // the locally cached sync database.
        let mut checked_official = false;
        if which::which("checkupdates").is_ok() {
            if let Ok(output) = Command::new("checkupdates").output() {
                // checkupdates exits with 2 when there is nothing to update.
                if output.status.success()
                    || output.status.code() == Some(2)
                    || !output.stdout.is_empty()
                {
                    for update in parse_pacman_updates(&String::from_utf8_lossy(&output.stdout)) {
                        if seen.insert(update.name.clone()) {
                            updates.push(update);
                        }
                    }
                    checked_official = true;
                }
            }
        }

        if !checked_official {
            if let Ok(output) = Command::new("pacman").args(["-Qu"]).output() {
                for update in parse_pacman_updates(&String::from_utf8_lossy(&output.stdout)) {
                    if seen.insert(update.name.clone()) {
                        updates.push(update);
                    }
                }
            }
        }

        // AUR packages are not covered by pacman/checkupdates.
        if let Ok(output) = Command::new(&self.aur_helper).args(["-Qua"]).output() {
            if output.status.success() || !output.stdout.is_empty() {
                for update in parse_pacman_updates(&String::from_utf8_lossy(&output.stdout)) {
                    if seen.insert(update.name.clone()) {
                        updates.push(update);
                    }
                }
            }
        }

        Ok(updates)
    }

    fn get_installed_packages(&self) -> Result<HashMap<String, String>> {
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

    fn get_explicit_packages(&self) -> Result<Vec<String>> {
        let output = Command::new("pacman")
            .args(["-Qeq"])
            .output()
            .context("Failed to run pacman -Qeq")?;

        if !output.status.success() {
            anyhow::bail!("pacman -Qeq failed");
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        Ok(stdout.lines().map(|s| s.to_string()).collect())
    }

    fn get_all_packages(&self) -> Result<Vec<String>> {
        let output = Command::new("pacman")
            .args(["-Qq"])
            .output()
            .context("Failed to run pacman -Qq")?;

        if !output.status.success() {
            anyhow::bail!("pacman -Qq failed");
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        Ok(stdout.lines().map(|s| s.to_string()).collect())
    }

    fn is_installed(&self, package: &str) -> bool {
        Command::new("pacman")
            .args(["-Q", package])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    fn get_package_version(&self, package: &str) -> Result<Option<String>> {
        let output = Command::new("pacman").args(["-Q", package]).output();

        match output {
            Ok(out) if out.status.success() => {
                let result = String::from_utf8_lossy(&out.stdout);
                let parts: Vec<&str> = result.trim().split_whitespace().collect();
                if parts.len() >= 2 {
                    Ok(Some(parts[1].to_string()))
                } else {
                    Ok(None)
                }
            }
            _ => Ok(None),
        }
    }

    fn is_available(&self, package: &str) -> bool {
        Command::new("pacman")
            .args(["-Si", package])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    fn check_package_exists(&self, package: &str) -> bool {
        // Check official repos first
        if self.is_available(package) {
            return true;
        }

        // Check via AUR helper
        Command::new("timeout")
            .args(["5", &self.aur_helper, "-Si", package])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    fn list_available_packages(&self) -> Result<Vec<String>> {
        let output = Command::new(&self.aur_helper)
            .args(["-Slq", "--color=never"])
            .stderr(std::process::Stdio::null())
            .output()
            .context("Failed to list available packages")?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        Ok(stdout.lines().map(|s| s.to_string()).collect())
    }

    fn package_info_command(&self) -> &str {
        // Returns the base command; callers append the package name
        // For fzf preview: "{aur_helper} -Si {1} --color=never"
        &self.aur_helper
    }

    fn compare_versions(&self, v1: &str, v2: &str) -> i32 {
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

    fn name(&self) -> &str {
        "pacman"
    }
}

/// Parse `pacman -Qu`, `checkupdates`, and AUR helper update output.
fn parse_pacman_updates(text: &str) -> Vec<PackageUpdate> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            let (left, available) = line
                .split_once(" -> ")
                .or_else(|| line.split_once("->"))?;
            let (name, current) = match left.rsplit_once(' ') {
                Some((name, current)) => (name, Some(current.to_string())),
                None => (left, None),
            };
            if name.is_empty() {
                return None;
            }
            Some(PackageUpdate {
                name: name.to_string(),
                current,
                available: Some(available.trim().to_string()),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pacman_update_lines() {
        let updates = parse_pacman_updates(
            "linux 6.14.1.arch1-1 -> 6.14.2.arch1-1\n\
             firefox 138.0-1 -> 139.0-1\n",
        );
        assert_eq!(updates.len(), 2);
        assert_eq!(updates[0].name, "linux");
        assert_eq!(updates[0].current.as_deref(), Some("6.14.1.arch1-1"));
        assert_eq!(updates[0].available.as_deref(), Some("6.14.2.arch1-1"));
    }

    #[test]
    fn ignores_non_update_lines() {
        assert!(parse_pacman_updates("error: no updates\n").is_empty());
    }
}
