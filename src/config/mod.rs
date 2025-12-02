use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Main configuration structure for dcli
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// Hostname of the current machine
    pub host: String,

    /// List of enabled module names (can include paths like "window-managers/hyprland")
    #[serde(default)]
    pub enabled_modules: Vec<String>,

    /// Additional packages to install (beyond base, host, and modules)
    #[serde(default)]
    pub additional_packages: Vec<PackageEntry>,

    /// Backup tool to use: "timeshift" or "snapper"
    #[serde(default)]
    pub backup_tool: Option<String>,

    /// Snapper configuration name (default: "root")
    #[serde(default = "default_snapper_config")]
    pub snapper_config: String,

    /// Flatpak installation scope: "user" or "system"
    #[serde(default = "default_flatpak_scope")]
    pub flatpak_scope: FlatpakScope,

    /// Automatically prune packages during sync (default: false)
    #[serde(default)]
    pub auto_prune: bool,
}

fn default_snapper_config() -> String {
    "root".to_string()
}

fn default_flatpak_scope() -> FlatpakScope {
    FlatpakScope::User
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum FlatpakScope {
    User,
    System,
}

impl FlatpakScope {
    pub fn as_flag(&self) -> &str {
        match self {
            FlatpakScope::User => "--user",
            FlatpakScope::System => "--system",
        }
    }
}

/// Package entry that can be either a simple string or an object with version constraints
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PackageEntry {
    /// Simple package name (e.g., "vim")
    Simple(String),

    /// Package with version constraint
    WithVersion {
        name: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        version: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        r#type: Option<PackageType>,
    },
}

impl PackageEntry {
    pub fn name(&self) -> &str {
        match self {
            PackageEntry::Simple(name) => {
                // Handle flatpak: prefix format
                if let Some(stripped) = name.strip_prefix("flatpak:") {
                    stripped
                } else {
                    name
                }
            }
            PackageEntry::WithVersion { name, .. } => name,
        }
    }

    pub fn version(&self) -> Option<&str> {
        match self {
            PackageEntry::Simple(_) => None,
            PackageEntry::WithVersion { version, .. } => version.as_deref(),
        }
    }

    pub fn package_type(&self) -> PackageType {
        match self {
            PackageEntry::Simple(name) => {
                if name.starts_with("flatpak:") {
                    PackageType::Flatpak
                } else {
                    PackageType::Pacman
                }
            }
            PackageEntry::WithVersion { r#type, .. } => {
                r#type.clone().unwrap_or(PackageType::Pacman)
            }
        }
    }

    pub fn constraint_type(&self) -> ConstraintType {
        match self.version() {
            None => ConstraintType::Latest,
            Some(v) if v.starts_with(">=") => ConstraintType::Minimum,
            Some(v) if v.starts_with('<') => ConstraintType::Maximum,
            Some(_) => ConstraintType::Exact,
        }
    }

    pub fn version_stripped(&self) -> Option<String> {
        self.version().map(|v| {
            v.trim_start_matches(">=")
                .trim_start_matches('<')
                .to_string()
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PackageType {
    Pacman,
    Flatpak,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConstraintType {
    Latest,
    Exact,
    Minimum,
    Maximum,
}

/// Package list file (base.yaml, host files, modules)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageList {
    /// Description of the package list
    #[serde(default)]
    pub description: String,

    /// List of packages
    #[serde(default)]
    pub packages: Vec<PackageEntry>,

    /// Packages to exclude (only in host files)
    #[serde(default)]
    pub exclude: Vec<String>,

    /// Conflicting modules (only in modules)
    #[serde(default)]
    pub conflicts: Vec<String>,

    /// Post-install hook script path (only in modules)
    #[serde(default)]
    pub post_install_hook: Option<String>,
}

/// State file tracking installed packages
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StateFile {
    /// List of installed packages with versions
    #[serde(default)]
    pub packages: Vec<InstalledPackage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledPackage {
    pub name: String,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,

    #[serde(default = "default_package_type")]
    pub r#type: PackageType,
}

fn default_package_type() -> PackageType {
    PackageType::Pacman
}

/// Configuration paths
#[derive(Debug, Clone)]
pub struct ConfigPaths {
    pub config_dir: PathBuf,
    pub config_file: PathBuf,
    pub packages_dir: PathBuf,
    pub state_dir: PathBuf,
    pub state_file: PathBuf,
    pub hooks_state_file: PathBuf,
    pub lockfile: PathBuf,
}

impl ConfigPaths {
    /// Create configuration paths from environment or defaults
    pub fn new() -> Result<Self> {
        let config_dir = if let Ok(custom) = std::env::var("ARCH_CONFIG_DIR") {
            PathBuf::from(custom)
        } else {
            let home = std::env::var("HOME").context("HOME environment variable not set")?;
            PathBuf::from(home).join(".config/arch-config")
        };

        let config_file = config_dir.join("config.yaml");
        let packages_dir = config_dir.join("packages");
        let state_dir = config_dir.join("state");
        let state_file = state_dir.join("installed.yaml");
        let hooks_state_file = state_dir.join("hooks-executed.yaml");
        let lockfile = state_dir.join("locked-versions.yaml");

        Ok(Self {
            config_dir,
            config_file,
            packages_dir,
            state_dir,
            state_file,
            hooks_state_file,
            lockfile,
        })
    }

    pub fn base_packages_file(&self) -> PathBuf {
        self.packages_dir.join("base.yaml")
    }

    pub fn host_packages_file(&self, hostname: &str) -> PathBuf {
        self.packages_dir
            .join("hosts")
            .join(format!("{}.yaml", hostname))
    }

    pub fn modules_dir(&self) -> PathBuf {
        self.packages_dir.join("modules")
    }

    pub fn module_file(&self, module_name: &str) -> PathBuf {
        self.modules_dir().join(format!("{}.yaml", module_name))
    }
}

impl Default for ConfigPaths {
    fn default() -> Self {
        Self::new().expect("Failed to create default config paths")
    }
}

/// Load main configuration file
pub fn load_config(paths: &ConfigPaths) -> Result<Config> {
    let content = std::fs::read_to_string(&paths.config_file).context(format!(
        "Failed to read config file: {:?}",
        paths.config_file
    ))?;

    serde_yaml::from_str(&content).context("Failed to parse config.yaml")
}

/// Load a package list file (base, host, or module)
pub fn load_package_list<P: AsRef<Path>>(path: P) -> Result<PackageList> {
    let content = std::fs::read_to_string(path.as_ref())
        .context(format!("Failed to read package list: {:?}", path.as_ref()))?;

    serde_yaml::from_str(&content).context("Failed to parse package list YAML")
}

/// Load state file
pub fn load_state(paths: &ConfigPaths) -> Result<StateFile> {
    if !paths.state_file.exists() {
        return Ok(StateFile {
            packages: Vec::new(),
        });
    }

    let content =
        std::fs::read_to_string(&paths.state_file).context("Failed to read state file")?;

    serde_yaml::from_str(&content).context("Failed to parse state file")
}

/// Save state file
pub fn save_state(paths: &ConfigPaths, state: &StateFile) -> Result<()> {
    std::fs::create_dir_all(&paths.state_dir).context("Failed to create state directory")?;

    let content = serde_yaml::to_string(state).context("Failed to serialize state")?;

    std::fs::write(&paths.state_file, content).context("Failed to write state file")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_package_entry_simple() {
        let entry = PackageEntry::Simple("vim".to_string());
        assert_eq!(entry.name(), "vim");
        assert_eq!(entry.package_type(), PackageType::Pacman);
        assert_eq!(entry.constraint_type(), ConstraintType::Latest);
    }

    #[test]
    fn test_package_entry_flatpak_prefix() {
        let entry = PackageEntry::Simple("flatpak:com.spotify.Client".to_string());
        assert_eq!(entry.name(), "com.spotify.Client");
        assert_eq!(entry.package_type(), PackageType::Flatpak);
    }

    #[test]
    fn test_package_entry_with_version() {
        let entry = PackageEntry::WithVersion {
            name: "vim".to_string(),
            version: Some("9.0.1234-1".to_string()),
            r#type: None,
        };
        assert_eq!(entry.name(), "vim");
        assert_eq!(entry.constraint_type(), ConstraintType::Exact);
    }

    #[test]
    fn test_package_entry_minimum_version() {
        let entry = PackageEntry::WithVersion {
            name: "git".to_string(),
            version: Some(">=2.40.0-1".to_string()),
            r#type: None,
        };
        assert_eq!(entry.constraint_type(), ConstraintType::Minimum);
        assert_eq!(entry.version_stripped(), Some("2.40.0-1".to_string()));
    }
}
