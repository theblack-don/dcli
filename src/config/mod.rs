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
    #[allow(dead_code)]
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

/// Package list file (base.yaml, host files, legacy modules)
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

/// Module structure - can be either legacy (single file) or directory-based
#[derive(Debug, Clone)]
pub enum ModuleStructure {
    /// Legacy format: single .yaml file with all content
    Legacy { path: PathBuf, content: PackageList },
    /// Directory format: module/ directory with module.yaml manifest
    Directory(DirectoryModule),
}

impl ModuleStructure {
    /// Get the description from either format
    pub fn description(&self) -> &str {
        match self {
            ModuleStructure::Legacy { content, .. } => &content.description,
            ModuleStructure::Directory(dir) => &dir.manifest.description,
        }
    }

    /// Get conflicts from either format
    pub fn conflicts(&self) -> &[String] {
        match self {
            ModuleStructure::Legacy { content, .. } => &content.conflicts,
            ModuleStructure::Directory(dir) => &dir.manifest.conflicts,
        }
    }

    /// Get post-install hook from either format
    pub fn post_install_hook(&self) -> Option<&str> {
        match self {
            ModuleStructure::Legacy { content, .. } => content.post_install_hook.as_deref(),
            ModuleStructure::Directory(dir) => dir.manifest.post_install_hook.as_deref(),
        }
    }

    /// Get all packages from either format
    pub fn packages(&self) -> Vec<PackageEntry> {
        match self {
            ModuleStructure::Legacy { content, .. } => content.packages.clone(),
            ModuleStructure::Directory(dir) => {
                // Merge packages from all package files
                let mut all_packages = Vec::new();
                for pkg_list in &dir.package_lists {
                    all_packages.extend(pkg_list.packages.clone());
                }
                all_packages
            }
        }
    }

    /// Get the root directory for this module (for resolving relative paths)
    pub fn root_dir(&self) -> PathBuf {
        match self {
            ModuleStructure::Legacy { path, .. } => {
                // For legacy modules, use the parent directory
                path.parent()
                    .map(|p| p.to_path_buf())
                    .unwrap_or_else(|| PathBuf::from("."))
            }
            ModuleStructure::Directory(dir) => dir.root.clone(),
        }
    }

    /// Check if this is a directory module
    pub fn is_directory(&self) -> bool {
        matches!(self, ModuleStructure::Directory(_))
    }
}

/// Directory-based module structure
#[derive(Debug, Clone)]
pub struct DirectoryModule {
    /// Root directory of the module
    pub root: PathBuf,

    /// Module manifest (module.yaml)
    pub manifest: ModuleManifest,

    /// Loaded package lists from all package YAML files
    pub package_lists: Vec<PackageList>,

    /// Package file paths (for reference)
    pub package_file_paths: Vec<PathBuf>,

    /// Scripts directory (if exists)
    pub scripts_dir: Option<PathBuf>,

    /// Dotfiles directory (if exists)
    pub dotfiles_dir: Option<PathBuf>,
}

/// Module manifest (module.yaml in directory-based modules)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleManifest {
    /// Description of the module
    #[serde(default)]
    pub description: String,

    /// Conflicting modules
    #[serde(default)]
    pub conflicts: Vec<String>,

    /// Post-install hook script path (relative to module directory)
    #[serde(default)]
    pub post_install_hook: Option<String>,

    /// Explicit list of package files to load (empty = auto-discover)
    #[serde(default)]
    pub package_files: Vec<String>,
}

/// State file tracking installed packages
#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct StateFile {
    /// List of installed packages with versions
    #[serde(default)]
    pub packages: Vec<InstalledPackage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct InstalledPackage {
    pub name: String,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,

    #[serde(default = "default_package_type")]
    pub r#type: PackageType,
}

#[allow(dead_code)]
fn default_package_type() -> PackageType {
    PackageType::Pacman
}

/// Configuration paths
#[derive(Debug, Clone)]
#[allow(dead_code)]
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

/// Load a package list file (base, host, or legacy module)
pub fn load_package_list<P: AsRef<Path>>(path: P) -> Result<PackageList> {
    let content = std::fs::read_to_string(path.as_ref())
        .context(format!("Failed to read package list: {:?}", path.as_ref()))?;

    serde_yaml::from_str(&content).context("Failed to parse package list YAML")
}

/// Load a module (detects legacy vs directory format automatically)
pub fn load_module<P: AsRef<Path>>(path: P) -> Result<ModuleStructure> {
    let path = path.as_ref();

    if path.is_file() {
        // Legacy format: single YAML file
        let content = load_package_list(path)?;
        Ok(ModuleStructure::Legacy {
            path: path.to_path_buf(),
            content,
        })
    } else if path.is_dir() {
        // Directory format: load module.yaml manifest
        let manifest_path = path.join("module.yaml");
        if !manifest_path.exists() {
            anyhow::bail!("Directory module must contain 'module.yaml': {:?}", path);
        }

        let manifest_content = std::fs::read_to_string(&manifest_path)
            .context(format!("Failed to read module.yaml: {:?}", manifest_path))?;

        let manifest: ModuleManifest =
            serde_yaml::from_str(&manifest_content).context("Failed to parse module.yaml")?;

        // Discover or load package files
        let package_file_paths = if manifest.package_files.is_empty() {
            // Auto-discover: find all *.yaml files except module.yaml
            discover_package_files(path)?
        } else {
            // Use explicit list from manifest
            manifest
                .package_files
                .iter()
                .map(|f| path.join(f))
                .collect()
        };

        // Load all package lists
        let mut package_lists = Vec::new();
        for pkg_path in &package_file_paths {
            if !pkg_path.exists() {
                anyhow::bail!("Package file not found: {:?}", pkg_path);
            }
            let pkg_list = load_package_list(pkg_path)?;
            package_lists.push(pkg_list);
        }

        // Check for scripts and dotfiles directories
        let scripts_dir = path.join("scripts");
        let scripts_dir = if scripts_dir.exists() && scripts_dir.is_dir() {
            Some(scripts_dir)
        } else {
            None
        };

        let dotfiles_dir = path.join("dotfiles");
        let dotfiles_dir = if dotfiles_dir.exists() && dotfiles_dir.is_dir() {
            Some(dotfiles_dir)
        } else {
            None
        };

        Ok(ModuleStructure::Directory(DirectoryModule {
            root: path.to_path_buf(),
            manifest,
            package_lists,
            package_file_paths,
            scripts_dir,
            dotfiles_dir,
        }))
    } else {
        anyhow::bail!("Module path is neither a file nor directory: {:?}", path)
    }
}

/// Discover package YAML files in a module directory (excludes module.yaml)
fn discover_package_files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();

    for entry in std::fs::read_dir(dir).context(format!("Failed to read directory: {:?}", dir))? {
        let entry = entry?;
        let path = entry.path();

        if path.is_file()
            && path.extension().map(|s| s == "yaml").unwrap_or(false)
            && path.file_name() != Some(std::ffi::OsStr::new("module.yaml"))
        {
            files.push(path);
        }
    }

    files.sort();
    Ok(files)
}

/// Validation result for modules
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ModuleValidationResult {
    pub module_name: String,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

impl ModuleValidationResult {
    pub fn new(module_name: String) -> Self {
        Self {
            module_name,
            errors: Vec::new(),
            warnings: Vec::new(),
        }
    }

    #[allow(dead_code)]
    pub fn has_errors(&self) -> bool {
        !self.errors.is_empty()
    }

    pub fn is_clean(&self) -> bool {
        self.errors.is_empty() && self.warnings.is_empty()
    }
}

/// Validate a module structure
pub fn validate_module(module: &ModuleStructure, module_name: &str) -> ModuleValidationResult {
    let mut result = ModuleValidationResult::new(module_name.to_string());

    match module {
        ModuleStructure::Legacy { content, .. } => {
            // Validate legacy module
            if content.description.is_empty() {
                result
                    .warnings
                    .push("Module has no description".to_string());
            }

            // Empty post_install_hook is fine - just ignore it
            // Only validate if hook is actually specified with a non-empty value
            if let Some(hook) = &content.post_install_hook {
                if !hook.is_empty() {
                    // Hook is specified - for legacy modules, we can't validate the path
                    // since it's resolved relative to config_dir at runtime
                    // Just check that it's not obviously invalid
                }
            }

            // Validate no duplicate packages
            let mut seen = std::collections::HashSet::new();
            for pkg in &content.packages {
                let name = pkg.name();
                if !seen.insert(name) {
                    result.errors.push(format!("Duplicate package: {}", name));
                }
            }
        }
        ModuleStructure::Directory(dir) => {
            // Validate directory module
            if dir.manifest.description.is_empty() {
                result
                    .warnings
                    .push("Module has no description".to_string());
            }

            // Validate package files exist and are non-empty
            if dir.package_lists.is_empty() {
                result
                    .warnings
                    .push("No package files found (module has no packages)".to_string());
            }

            // Check for empty package files
            for (idx, pkg_list) in dir.package_lists.iter().enumerate() {
                if pkg_list.packages.is_empty() {
                    let file_name = dir
                        .package_file_paths
                        .get(idx)
                        .and_then(|p| p.file_name())
                        .and_then(|n| n.to_str())
                        .unwrap_or("unknown");
                    result
                        .warnings
                        .push(format!("Package file '{}' is empty", file_name));
                }
            }

            // Validate post-install hook exists if specified (non-empty)
            if let Some(hook) = &dir.manifest.post_install_hook {
                if !hook.is_empty() {
                    // Hook is specified - validate it exists
                    let hook_path = if Path::new(hook).is_absolute() {
                        PathBuf::from(hook)
                    } else {
                        dir.root.join(hook)
                    };

                    if !hook_path.exists() {
                        result.errors.push(format!(
                            "post_install_hook script not found: {} (resolved to {:?})",
                            hook, hook_path
                        ));
                    } else if !hook_path.is_file() {
                        result
                            .errors
                            .push(format!("post_install_hook is not a file: {}", hook));
                    }

                    // If hook is in scripts/ subdirectory, ensure it's in our scripts dir
                    if hook.starts_with("scripts/") && dir.scripts_dir.is_none() {
                        result.errors.push(
                            "post_install_hook references 'scripts/' but scripts directory doesn't exist".to_string()
                        );
                    }
                }
            }

            // Warn if scripts directory exists but no hook
            if dir.scripts_dir.is_some() && dir.manifest.post_install_hook.is_none() {
                result.warnings.push(
                    "scripts/ directory exists but no post_install_hook is configured".to_string(),
                );
            }

            // Warn if dotfiles directory exists (not yet supported)
            if dir.dotfiles_dir.is_some() {
                result.warnings.push(
                    "dotfiles/ directory found but dotfiles support is not yet implemented"
                        .to_string(),
                );
            }

            // Validate no duplicate packages across all package files
            let mut seen = std::collections::HashSet::new();
            for pkg_list in &dir.package_lists {
                for pkg in &pkg_list.packages {
                    let name = pkg.name();
                    if !seen.insert(name) {
                        result
                            .errors
                            .push(format!("Duplicate package across files: {}", name));
                    }
                }
            }

            // Validate package files in manifest actually exist
            for specified_file in &dir.manifest.package_files {
                let file_path = dir.root.join(specified_file);
                if !file_path.exists() {
                    result.errors.push(format!(
                        "Package file specified in manifest not found: {}",
                        specified_file
                    ));
                }
            }
        }
    }

    result
}

/// Load state file
#[allow(dead_code)]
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
#[allow(dead_code)]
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
