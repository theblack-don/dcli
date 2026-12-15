use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Deserialize;

use crate::config::{
    Config, DotfileEntry, FlatpakScope, ModuleManifest, ModuleProcessing, NixFlakeInput,
    NixGuiPackage, NixosConfig, PackageEntry, PackageType, RunHooksAsUser, ServiceScope,
    ServicesConfig,
};

#[derive(Debug, Clone)]
pub struct NixModule {
    pub path: PathBuf,
    pub description: String,
    pub packages: Vec<PackageEntry>,
    /// Nix GUI packages (launcher entries; nix graphics stack)
    pub nix_gui_packages: Vec<NixGuiPackage>,
    /// Nix GUI packages wrapped for host GPU libraries
    pub nix_wrapped_packages: Vec<NixGuiPackage>,
    /// Named flake inputs referenced by nix package entries
    pub nix_flakes: BTreeMap<String, NixFlakeInput>,
    /// NixOS system-side configuration contributed by this module
    pub nixos: NixosConfig,
    pub deb_packages: Vec<String>,
    /// COPR repositories to enable before installing native packages
    pub copr_repos: Vec<String>,
    pub services: ServicesConfig,
    pub conflicts: Vec<String>,
    pub pre_install_hook: Option<String>,
    pub post_install_hook: Option<String>,
    pub hook_behavior: String,
    pub pre_hook_behavior: Option<String>,
    pub post_hook_behavior: Option<String>,
    pub post_disable_hook: Option<String>,
    pub post_disable_behavior: Option<String>,
    pub run_hooks_as_user: RunHooksAsUser,
    pub metadata: Option<serde_json::Value>,
    pub author: Option<String>,
    pub version: Option<String>,
    pub category: Option<String>,
    pub tags: Vec<String>,
    pub license: Option<String>,
    pub upstream_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NixValidationResult {
    pub valid: bool,
    pub errors: Vec<NixError>,
    pub warnings: Vec<String>,
}

impl NixValidationResult {
    pub fn new() -> Self {
        Self {
            valid: true,
            errors: Vec::new(),
            warnings: Vec::new(),
        }
    }

    pub fn add_error(&mut self, error: NixError) {
        self.valid = false;
        self.errors.push(error);
    }

    pub fn add_warning(&mut self, warning: String) {
        self.warnings.push(warning);
    }
}

impl Default for NixValidationResult {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct NixError {
    pub kind: NixErrorKind,
    pub message: String,
    pub line: Option<u32>,
    pub hint: Option<String>,
}

impl std::fmt::Display for NixError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(line) = self.line {
            write!(f, "Line {}: ", line)?;
        }
        write!(f, "{}", self.message)?;
        if let Some(hint) = &self.hint {
            write!(f, "\n  HINT: {}", hint)?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub enum NixErrorKind {
    SyntaxError,
    EvalError,
    MissingField,
    InvalidType,
    InvalidValue,
    FileNotFound,
    NixNotInstalled,
    AccessDenied,
}

/// A GUI package entry in a Nix config: either a plain name or
/// `{ name = "..."; wrapper = true|false; }`.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum NixGuiPackageEntry {
    Name(String),
    Detailed {
        name: String,
        #[serde(default)]
        wrapper: Option<bool>,
        #[serde(default)]
        flake: Option<String>,
        #[serde(default)]
        package: Option<String>,
    },
}

impl NixGuiPackageEntry {
    fn into_gui_package(self, default_wrapper: bool) -> NixGuiPackage {
        match self {
            NixGuiPackageEntry::Name(name) => NixGuiPackage {
                name,
                wrapper: default_wrapper,
                flake: None,
                package: None,
            },
            NixGuiPackageEntry::Detailed {
                name,
                wrapper,
                flake,
                package,
            } => NixGuiPackage {
                name,
                wrapper: wrapper.unwrap_or(default_wrapper),
                flake,
                package,
            },
        }
    }

    /// Package reference used by the install path. Flake-backed entries become
    /// `"<input>#<attr>"`, which the normal Nix package resolver understands.
    pub fn install_reference(&self) -> String {
        match self {
            NixGuiPackageEntry::Name(name) => extract_name_from_store_path(name),
            NixGuiPackageEntry::Detailed {
                name,
                flake,
                package,
                ..
            } => match flake {
                Some(flake) => format!(
                    "{}#{}",
                    flake,
                    package.as_deref().unwrap_or("default")
                ),
                None => extract_name_from_store_path(name),
            },
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct NixConfigRaw {
    pub host: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub import: Vec<String>,
    #[serde(default)]
    pub enabled_modules: Vec<String>,
    #[serde(default)]
    pub packages: Vec<NixPackageEntry>,
    #[serde(default)]
    pub flatpak_packages: Vec<NixFlatpakEntry>,
    #[serde(default)]
    pub nix_packages: Vec<String>,
    #[serde(default)]
    pub nix_gui_packages: Vec<NixGuiPackageEntry>,
    #[serde(default)]
    pub nix_wrapped_packages: Vec<NixGuiPackageEntry>,
    #[serde(default)]
    pub nix_flakes: BTreeMap<String, NixFlakeInput>,
    #[serde(default)]
    pub nixos: Option<NixNixosConfigRaw>,
    #[serde(default)]
    pub exclude: Vec<String>,
    #[serde(default)]
    pub additional_packages: Vec<NixPackageEntry>,
    #[serde(default)]
    pub auto_prune: bool,
    #[serde(default = "default_module_processing_serde")]
    pub module_processing: String,
    #[serde(default)]
    pub strict_package_order: bool,
    #[serde(default)]
    pub services: NixServicesRaw,
    #[serde(default)]
    pub enabled_service_profiles: Vec<String>,
    #[serde(default)]
    pub flatpak_scope: String,
    #[serde(default)]
    pub flatpak_remote: Option<String>,
    #[serde(default)]
    pub flatpak_languages: Vec<String>,
    #[serde(default)]
    pub copr_repos: Vec<String>,
    #[serde(default)]
    pub update_hooks: Option<NixUpdateHooksRaw>,
    #[serde(default)]
    pub default_apps: Option<NixDefaultAppsRaw>,
    #[serde(default)]
    pub theming: Option<NixThemingRaw>,
    #[serde(default)]
    pub editor: Option<String>,
    #[serde(default)]
    pub package_manager: Option<String>,
    #[serde(default)]
    pub aur_helper: Option<String>,
    #[serde(default)]
    pub sync_sudo: bool,
    #[serde(default)]
    pub auto_commit: bool,
    #[serde(default)]
    pub nix: Option<NixNixConfigRaw>,
    #[serde(default)]
    pub nvidia: Option<NixNvidiaConfigRaw>,
    #[serde(default)]
    pub config_backups: Option<NixConfigBackupsRaw>,
    #[serde(default)]
    pub system_backups: Option<NixSystemBackupsRaw>,
    #[serde(default)]
    #[allow(dead_code)]
    pub run_hooks_as_user: Option<serde_json::Value>,
}

fn default_module_processing_serde() -> String {
    "parallel".to_string()
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct NixServicesRaw {
    #[serde(default)]
    pub enabled: Vec<String>,
    #[serde(default)]
    pub disabled: Vec<String>,
    #[serde(default)]
    pub scope: String,
}

impl Default for NixServicesRaw {
    fn default() -> Self {
        Self {
            enabled: Vec::new(),
            disabled: Vec::new(),
            scope: "system".to_string(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct NixUpdateHooksRaw {
    #[serde(default)]
    pub pre_update: Option<String>,
    #[serde(default)]
    pub post_update: Option<String>,
    #[serde(default = "default_hook_behavior_serde")]
    pub behavior: String,
    #[serde(default)]
    pub devel: bool,
    #[serde(default)]
    pub run_as_user: bool,
}

fn default_hook_behavior_serde() -> String {
    "ask".to_string()
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct NixDefaultAppsRaw {
    #[serde(default)]
    pub scope: Option<String>,
    #[serde(default)]
    pub browser: Option<String>,
    #[serde(default)]
    pub text_editor: Option<String>,
    #[serde(default)]
    pub file_manager: Option<String>,
    #[serde(default)]
    pub terminal: Option<String>,
    #[serde(default)]
    pub video_player: Option<String>,
    #[serde(default)]
    pub audio_player: Option<String>,
    #[serde(default)]
    pub image_viewer: Option<String>,
    #[serde(default)]
    pub pdf_viewer: Option<String>,
    #[serde(default)]
    pub mime_types: Option<std::collections::HashMap<String, String>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct NixThemingRaw {
    #[serde(default)]
    pub scope: Option<String>,
    #[serde(default)]
    pub cursor: Option<NixCursorRaw>,
    #[serde(default)]
    pub icons: Option<String>,
    #[serde(default)]
    pub theme: Option<String>,
    #[serde(default)]
    pub dark_or_light: Option<String>,
    #[serde(default)]
    pub font: Option<NixFontRaw>,
    #[serde(default)]
    pub gtk: Option<NixGtkThemingRaw>,
    #[serde(default)]
    pub qt: Option<NixQtThemingRaw>,
    #[serde(default)]
    pub env_vars: Option<std::collections::HashMap<String, String>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NixCursorRaw {
    pub theme: String,
    #[serde(default)]
    pub size: Option<u32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NixFontRaw {
    #[serde(default)]
    pub family: Option<String>,
    #[serde(default)]
    pub size: Option<f32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NixGtkThemingRaw {
    #[serde(default)]
    pub decorations: Option<bool>,
    #[serde(default)]
    pub primary_button: Option<String>,
    #[serde(default)]
    pub enable_animations: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NixQtThemingRaw {
    #[serde(default)]
    pub backend: Option<String>,
    #[serde(default)]
    pub style: Option<String>,
    #[serde(default)]
    pub icon_theme: Option<String>,
    #[serde(default)]
    pub font: Option<NixFontRaw>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NixNixConfigRaw {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub home_manager_enabled: bool,
    #[serde(default)]
    pub nix_profile_enabled: bool,
    #[serde(default)]
    pub allow_unfree: bool,
    #[serde(default)]
    pub nixos_enabled: bool,
    #[serde(default)]
    pub flake_enabled: bool,
    #[serde(default)]
    pub nixpkgs_channel: Option<String>,
    #[serde(default)]
    pub home_manager_channel: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct NixNixosConfigRaw {
    #[serde(default)]
    pub system_packages: Vec<String>,
    #[serde(default)]
    pub config: Option<String>,
}

impl NixNixosConfigRaw {
    fn into_config(self) -> NixosConfig {
        NixosConfig {
            system_packages: self.system_packages,
            config: self.config,
        }
    }
}

/// NVIDIA driver update protection (Fedora/dnf only)
#[derive(Debug, Clone, Deserialize)]
pub struct NixNvidiaConfigRaw {
    #[serde(default)]
    pub enabled: bool,
    /// "auto" | "akmod" | "kmod" | "dkms" | "proprietary"
    #[serde(default)]
    pub driver: Option<String>,
    #[serde(default = "default_true_serde")]
    pub check_updates: bool,
    #[serde(default = "default_true_serde")]
    pub notify: bool,
    #[serde(default)]
    pub installer_path: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NixConfigBackupsRaw {
    #[serde(default = "default_true_serde")]
    pub enabled: bool,
    #[serde(default = "default_max_backups_serde")]
    pub max_backups: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NixSystemBackupsRaw {
    #[serde(default = "default_true_serde")]
    pub enabled: bool,
    #[serde(default = "default_true_serde")]
    pub backup_on_sync: bool,
    #[serde(default = "default_true_serde")]
    pub backup_on_update: bool,
    #[serde(default)]
    pub tool: Option<String>,
    #[serde(default = "default_snapper_config_serde")]
    pub snapper_config: String,
    #[serde(default = "default_max_backups_serde")]
    pub max_backups: u32,
}

fn default_true_serde() -> bool {
    true
}

fn default_max_backups_serde() -> u32 {
    5
}

fn default_snapper_config_serde() -> String {
    "root".to_string()
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct NixModuleRaw {
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub packages: Vec<NixPackageEntry>,
    #[serde(default)]
    pub flatpak_packages: Vec<NixFlatpakEntry>,
    #[serde(default)]
    pub nix_packages: Vec<String>,
    #[serde(default)]
    pub nix_gui_packages: Vec<NixGuiPackageEntry>,
    #[serde(default)]
    pub nix_wrapped_packages: Vec<NixGuiPackageEntry>,
    #[serde(default)]
    pub nix_flakes: BTreeMap<String, NixFlakeInput>,
    #[serde(default)]
    pub nixos: Option<NixNixosConfigRaw>,
    #[serde(default)]
    pub deb_packages: Vec<String>,
    #[serde(default)]
    pub copr_repos: Vec<String>,
    #[serde(default)]
    pub conflicts: Vec<String>,
    #[serde(default)]
    pub services: Option<NixServicesRaw>,
    #[serde(default = "default_hook_behavior_serde")]
    pub hook_behavior: String,
    #[serde(default)]
    pub pre_install_hook: Option<String>,
    #[serde(default)]
    pub post_install_hook: Option<String>,
    #[serde(default)]
    pub pre_hook_behavior: Option<String>,
    #[serde(default)]
    pub post_hook_behavior: Option<String>,
    #[serde(default)]
    pub post_disable_hook: Option<String>,
    #[serde(default)]
    pub post_disable_behavior: Option<String>,
    #[serde(default)]
    pub run_hooks_as_user: Option<serde_json::Value>,
    #[serde(default)]
    pub dotfiles: Option<Vec<NixDotfileEntry>>,
    #[serde(default)]
    pub dotfiles_sync: Option<bool>,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub upstream_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct NixDotfileEntry {
    pub source: String,
    pub target: String,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub ignore: Vec<String>,
    #[serde(default)]
    pub on_conflict: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum NixPackageEntry {
    Simple(String),
    WithType {
        name: String,
        #[serde(default)]
        r#type: Option<String>,
        #[serde(default)]
        remote: Option<String>,
        #[serde(default)]
        source: Option<String>,
        #[serde(default)]
        languages: Vec<String>,
    },
}

/// A flatpak package in a Nix module: either a plain app ID / bundle path or
/// an attribute set with `remote`, `source`, and `languages` options.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum NixFlatpakEntry {
    Simple(String),
    WithOptions {
        name: String,
        #[serde(default)]
        remote: Option<String>,
        #[serde(default)]
        source: Option<String>,
        #[serde(default)]
        languages: Vec<String>,
    },
}

impl NixFlatpakEntry {
    pub fn to_package_entry(&self) -> PackageEntry {
        match self {
            NixFlatpakEntry::Simple(name) => {
                PackageEntry::with_type(name.clone(), PackageType::Flatpak)
            }
            NixFlatpakEntry::WithOptions {
                name,
                remote,
                source,
                languages,
            } => PackageEntry::WithType {
                name: name.clone(),
                r#type: Some(PackageType::Flatpak),
                remote: remote.clone(),
                source: source.clone(),
                languages: languages.clone(),
            },
        }
    }
}

impl NixPackageEntry {
    pub fn to_package_entry(&self) -> PackageEntry {
        match self {
            NixPackageEntry::Simple(name) => {
                if let Some(stripped) = name.strip_prefix("flatpak:") {
                    PackageEntry::with_type(stripped.to_string(), PackageType::Flatpak)
                } else if let Some(stripped) = name.strip_prefix("nix:") {
                    PackageEntry::with_type(stripped.to_string(), PackageType::Nix)
                } else {
                    PackageEntry::Simple(name.clone())
                }
            }
            NixPackageEntry::WithType {
                name,
                r#type,
                remote,
                source,
                languages,
            } => {
                let pkg_type = match r#type.as_deref() {
                    Some("flatpak") => Some(PackageType::Flatpak),
                    Some("nix") => Some(PackageType::Nix),
                    Some("deb") => Some(PackageType::Deb),
                    _ => None,
                };
                PackageEntry::WithType {
                    name: name.clone(),
                    r#type: pkg_type,
                    remote: remote.clone(),
                    source: source.clone(),
                    languages: languages.clone(),
                }
            }
        }
    }
}

fn parse_run_hooks_as_user(value: &Option<serde_json::Value>) -> RunHooksAsUser {
    match value {
        None => RunHooksAsUser::Bool(false),
        Some(serde_json::Value::Bool(b)) => RunHooksAsUser::Bool(*b),
        Some(serde_json::Value::String(s)) => RunHooksAsUser::Username(s.clone()),
        Some(serde_json::Value::Null) => RunHooksAsUser::Bool(false),
        _ => RunHooksAsUser::Bool(false),
    }
}

/// Extract the package name from a Nix store path or version-suffixed name.
/// - `/nix/store/<hash>-<name>-<version>` -> `<name>`
/// - `<name>-<version>` (e.g. `btop-1.3.2`) -> `<name>`
/// - plain name (e.g. `btop`) -> `btop` (unchanged)
pub fn extract_name_from_store_path(path: &str) -> String {
    let trimmed = path.trim();

    // Flake refs and installables are not package names; preserve them so
    // resolution can still see the input/URL and attribute path. In particular
    // do not strip a trailing "-<digits>" from an attr such as "foo-2".
    if trimmed.contains(':')
        || trimmed.contains('#')
        || (trimmed.contains('/') && !trimmed.starts_with("/nix/store/"))
    {
        return trimmed.to_string();
    }

    // Check if it looks like a nix store path
    if trimmed.starts_with("/nix/store/") {
        // Get the basename: <hash>-<name>-<version> or <hash>-<name>
        if let Some(basename) = trimmed.rsplit('/').next() {
            // Strip the 32-char base32 hash + '-'
            if basename.len() > 33 {
                let rest = &basename[33..]; // skip "<hash>-"
                // Try to strip a version suffix (last `-<digit>...` segment)
                if let Some(dash_pos) = rest.rfind('-') {
                    let after_dash = &rest[dash_pos + 1..];
                    // If the part after the last '-' starts with a digit, treat it as version
                    if after_dash.starts_with(|c: char| c.is_ascii_digit()) {
                        return rest[..dash_pos].to_string();
                    }
                }
                return rest.to_string();
            }
        }
    }
    
    // For non-store-path names, strip any trailing version suffix (e.g., "btop-1.3.2" -> "btop")
    if let Some(hyphen_pos) = trimmed.rfind('-') {
        let suffix = &trimmed[hyphen_pos + 1..];
        if suffix.starts_with(|c: char| c.is_ascii_digit()) {
            return trimmed[..hyphen_pos].to_string();
        }
    }
    
    trimmed.to_string()
}

impl NixConfigRaw {
    #[allow(deprecated)]
    pub fn to_config(self) -> Config {
        let mut packages: Vec<PackageEntry> = self
            .packages
            .iter()
            .map(|e| e.to_package_entry())
            .collect();

        for fp in &self.flatpak_packages {
            packages.push(fp.to_package_entry());
        }

        for np in &self.nix_packages {
            // Extract the attribute name from store paths if needed
            let name = extract_name_from_store_path(np);
            packages.push(PackageEntry::with_type(name, PackageType::Nix));
        }

        // GUI packages install like other nix packages; the list they were
        // declared in decides whether they get a host-library wrapper.
        let nix_gui_packages: Vec<NixGuiPackage> = self
            .nix_gui_packages
            .iter()
            .cloned()
            .map(|entry| {
                let pkg = entry.into_gui_package(false);
                NixGuiPackage {
                    name: if pkg.flake.is_some() {
                        pkg.name
                    } else {
                        extract_name_from_store_path(&pkg.name)
                    },
                    wrapper: pkg.wrapper,
                    flake: pkg.flake,
                    package: pkg.package,
                }
            })
            .collect();

        let nix_wrapped_packages: Vec<NixGuiPackage> = self
            .nix_wrapped_packages
            .iter()
            .cloned()
            .map(|entry| {
                let pkg = entry.into_gui_package(true);
                NixGuiPackage {
                    name: if pkg.flake.is_some() {
                        pkg.name
                    } else {
                        extract_name_from_store_path(&pkg.name)
                    },
                    wrapper: pkg.wrapper,
                    flake: pkg.flake,
                    package: pkg.package,
                }
            })
            .collect();

        for gp in nix_gui_packages.iter().chain(nix_wrapped_packages.iter()) {
            packages.push(PackageEntry::with_type(
                gp.install_reference(),
                PackageType::Nix,
            ));
        }

        let module_processing = match self.module_processing.as_str() {
            "sequential" => ModuleProcessing::Sequential,
            _ => ModuleProcessing::Parallel,
        };

        let flatpak_scope = match self.flatpak_scope.as_str() {
            "system" => FlatpakScope::System,
            _ => FlatpakScope::User,
        };

        let services = ServicesConfig {
            enabled: self.services.enabled,
            disabled: self.services.disabled,
            scope: match self.services.scope.as_str() {
                "user" => ServiceScope::User,
                _ => ServiceScope::System,
            },
        };

        let update_hooks = if let Some(h) = self.update_hooks {
            crate::config::UpdateHooksConfig {
                pre_update: h.pre_update,
                post_update: h.post_update,
                behavior: h.behavior,
                devel: h.devel,
                run_as_user: h.run_as_user,
            }
        } else {
            crate::config::UpdateHooksConfig::default()
        };

        let default_apps = if let Some(a) = self.default_apps {
            let mut apps = crate::config::DefaultAppsConfig::default();
            apps.scope = match a.scope.as_deref() {
                Some("user") => crate::config::DefaultsScope::User,
                _ => crate::config::DefaultsScope::System,
            };
            apps.browser = a.browser;
            apps.text_editor = a.text_editor;
            apps.file_manager = a.file_manager;
            apps.terminal = a.terminal;
            apps.video_player = a.video_player;
            apps.audio_player = a.audio_player;
            apps.image_viewer = a.image_viewer;
            apps.pdf_viewer = a.pdf_viewer;
            apps.mime_types = a.mime_types.unwrap_or_default();
            apps
        } else {
            crate::config::DefaultAppsConfig::default()
        };

        let theming = if let Some(t) = self.theming {
            crate::config::ThemingConfig {
                scope: match t.scope.as_deref() {
                    Some("system") => crate::config::ThemingScope::System,
                    _ => crate::config::ThemingScope::User,
                },
                cursor: t.cursor.map(|c| crate::config::CursorConfig {
                    theme: c.theme,
                    size: c.size,
                }),
                icons: t.icons,
                theme: t.theme,
                dark_or_light: t.dark_or_light,
                font: t.font.map(|f| crate::config::FontConfig {
                    family: f.family,
                    size: f.size,
                }),
                gtk: t.gtk.map(|g| crate::config::GtkThemingConfig {
                    decorations: g.decorations,
                    primary_button: g.primary_button,
                    enable_animations: g.enable_animations,
                }),
                qt: t.qt.map(|q| crate::config::QtThemingConfig {
                    backend: match q.backend.as_deref() {
                        Some("kde") => crate::config::QtBackend::Kde,
                        Some("qt5ct") => crate::config::QtBackend::Qt5ct,
                        _ => crate::config::QtBackend::Auto,
                    },
                    style: q.style,
                    icon_theme: q.icon_theme,
                    font: q.font.map(|f| crate::config::FontConfig {
                        family: f.family,
                        size: f.size,
                    }),
                }),
                env_vars: t.env_vars.unwrap_or_default(),
            }
        } else {
            crate::config::ThemingConfig::default()
        };

        let config_backups = if let Some(b) = self.config_backups {
            crate::config::ConfigBackupsSettings {
                enabled: b.enabled,
                max_backups: b.max_backups,
            }
        } else {
            crate::config::ConfigBackupsSettings::default()
        };

        let system_backups = if let Some(b) = self.system_backups {
            crate::config::SystemBackupsSettings {
                enabled: b.enabled,
                backup_on_sync: b.backup_on_sync,
                backup_on_update: b.backup_on_update,
                tool: b.tool,
                snapper_config: b.snapper_config,
                max_backups: b.max_backups,
            }
        } else {
            crate::config::SystemBackupsSettings::default()
        };

        let nix = if let Some(n) = self.nix {
            crate::config::NixConfig {
                enabled: n.enabled,
                home_manager_enabled: n.home_manager_enabled,
                nix_profile_enabled: n.nix_profile_enabled,
                allow_unfree: n.allow_unfree,
                nixos_enabled: n.nixos_enabled,
                flake_enabled: n.flake_enabled,
                nixpkgs_channel: n
                    .nixpkgs_channel
                    .unwrap_or_else(|| "nixpkgs-unstable".to_string()),
                home_manager_channel: n
                    .home_manager_channel
                    .unwrap_or_else(|| "release-25.05".to_string()),
            }
        } else {
            crate::config::NixConfig::default()
        };

        let nixos = self
            .nixos
            .map(NixNixosConfigRaw::into_config)
            .unwrap_or_default();

        let nvidia = if let Some(n) = self.nvidia {
            crate::config::NvidiaConfig {
                enabled: n.enabled,
                driver: match n.driver.as_deref() {
                    Some("akmod") => crate::config::NvidiaDriverType::Akmod,
                    Some("kmod") => crate::config::NvidiaDriverType::Kmod,
                    Some("dkms") => crate::config::NvidiaDriverType::Dkms,
                    Some("proprietary") => crate::config::NvidiaDriverType::Proprietary,
                    _ => crate::config::NvidiaDriverType::Auto,
                },
                check_updates: n.check_updates,
                notify: n.notify,
                installer_path: n.installer_path,
            }
        } else {
            crate::config::NvidiaConfig::default()
        };

        let package_manager = self.package_manager.and_then(|s| match s.as_str() {
            "pacman" => Some(crate::config::PackageManagerType::Pacman),
            "apt" => Some(crate::config::PackageManagerType::Apt),
            "dnf" => Some(crate::config::PackageManagerType::Dnf),
            _ => None,
        });

        let additional_packages: Vec<PackageEntry> = self
            .additional_packages
            .iter()
            .map(|e| e.to_package_entry())
            .collect();

        Config {
            host: self.host,
            description: self.description,
            import: self.import,
            enabled_modules: self.enabled_modules,
            packages,
            exclude: self.exclude,
            additional_packages,
            nix_gui_packages,
            nix_wrapped_packages,
            nix_flakes: self.nix_flakes,
            backup_tool: None,
            snapper_config: system_backups.snapper_config.clone(),
            flatpak_scope,
            flatpak_remote: self.flatpak_remote,
            flatpak_languages: self.flatpak_languages,
            copr_repos: self.copr_repos,
            auto_prune: self.auto_prune,
            module_processing,
            strict_package_order: self.strict_package_order,
            config_backups,
            system_backups,
            services,
            enabled_service_profiles: self.enabled_service_profiles,
            update_hooks,
            default_apps,
            theming,
            editor: self.editor,
            package_manager,
            aur_helper: self.aur_helper,
            sync_sudo: self.sync_sudo,
            auto_commit: self.auto_commit,
            nix,
            nixos,
            nvidia,
        }
    }
}

impl NixModuleRaw {
    pub fn to_nix_module(self, path: PathBuf) -> NixModule {
        let mut packages: Vec<PackageEntry> = self
            .packages
            .iter()
            .map(|e| e.to_package_entry())
            .collect();

        for fp in &self.flatpak_packages {
            packages.push(fp.to_package_entry());
        }

        for np in &self.nix_packages {
            // Extract the attribute name from store paths if needed
            let name = extract_name_from_store_path(np);
            packages.push(PackageEntry::with_type(name, PackageType::Nix));
        }

        // GUI packages install like other nix packages; the list they were
        // declared in decides whether they get a host-library wrapper.
        let nix_gui_packages: Vec<NixGuiPackage> = self
            .nix_gui_packages
            .iter()
            .cloned()
            .map(|entry| {
                let pkg = entry.into_gui_package(false);
                NixGuiPackage {
                    name: if pkg.flake.is_some() {
                        pkg.name
                    } else {
                        extract_name_from_store_path(&pkg.name)
                    },
                    wrapper: pkg.wrapper,
                    flake: pkg.flake,
                    package: pkg.package,
                }
            })
            .collect();

        let nix_wrapped_packages: Vec<NixGuiPackage> = self
            .nix_wrapped_packages
            .iter()
            .cloned()
            .map(|entry| {
                let pkg = entry.into_gui_package(true);
                NixGuiPackage {
                    name: if pkg.flake.is_some() {
                        pkg.name
                    } else {
                        extract_name_from_store_path(&pkg.name)
                    },
                    wrapper: pkg.wrapper,
                    flake: pkg.flake,
                    package: pkg.package,
                }
            })
            .collect();

        for gp in nix_gui_packages.iter().chain(nix_wrapped_packages.iter()) {
            packages.push(PackageEntry::with_type(
                gp.install_reference(),
                PackageType::Nix,
            ));
        }

        let services = if let Some(s) = self.services {
            ServicesConfig {
                enabled: s.enabled,
                disabled: s.disabled,
                scope: match s.scope.as_str() {
                    "user" => ServiceScope::User,
                    _ => ServiceScope::System,
                },
            }
        } else {
            ServicesConfig::default()
        };

        let run_hooks_as_user = parse_run_hooks_as_user(&self.run_hooks_as_user);
        let nixos = self
            .nixos
            .map(NixNixosConfigRaw::into_config)
            .unwrap_or_default();

        NixModule {
            path,
            description: self.description,
            packages,
            nix_gui_packages,
            nix_wrapped_packages,
            nix_flakes: self.nix_flakes,
            nixos,
            deb_packages: self.deb_packages,
            copr_repos: self.copr_repos,
            services,
            conflicts: self.conflicts,
            pre_install_hook: self.pre_install_hook,
            post_install_hook: self.post_install_hook,
            hook_behavior: self.hook_behavior,
            pre_hook_behavior: self.pre_hook_behavior,
            post_hook_behavior: self.post_hook_behavior,
            post_disable_hook: self.post_disable_hook,
            post_disable_behavior: self.post_disable_behavior,
            run_hooks_as_user,
            metadata: None,
            author: self.author,
            version: self.version,
            category: self.category,
            tags: self.tags,
            license: self.license,
            upstream_url: self.upstream_url,
        }
    }

    pub fn to_module_manifest(self) -> ModuleManifest {
        let run_hooks_as_user = parse_run_hooks_as_user(&self.run_hooks_as_user);
        let nixos = self
            .nixos
            .map(NixNixosConfigRaw::into_config)
            .unwrap_or_default();

        ModuleManifest {
            description: self.description,
            conflicts: self.conflicts,
            copr_repos: self.copr_repos,
            nix_flakes: self.nix_flakes,
            nixos,
            pre_install_hook: self.pre_install_hook,
            post_install_hook: self.post_install_hook,
            hook_behavior: self.hook_behavior,
            pre_hook_behavior: self.pre_hook_behavior,
            post_hook_behavior: self.post_hook_behavior,
            run_hooks_as_user,
            post_disable_hook: self.post_disable_hook,
            post_disable_behavior: self.post_disable_behavior,
            package_files: Vec::new(),
            dotfiles_sync: self.dotfiles_sync,
            dotfiles: self
                .dotfiles
                .unwrap_or_default()
                .into_iter()
                .map(|d| DotfileEntry {
                    source: d.source,
                    target: d.target,
                    mode: d.mode,
                    ignore: d.ignore,
                    on_conflict: d.on_conflict,
                })
                .collect(),
            author: self.author,
            version: self.version,
            category: self.category,
            tags: self.tags,
            license: self.license,
            upstream_url: self.upstream_url,
        }
    }
}



#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_nix_flatpak_entry_simple_and_options() {
        let simple: NixFlatpakEntry = serde_json::from_str("\"com.spotify.Client\"").unwrap();
        let entry = simple.to_package_entry();
        assert_eq!(entry.name(), "com.spotify.Client");
        assert_eq!(entry.package_type(), PackageType::Flatpak);

        let with_options: NixFlatpakEntry = serde_json::from_str(
            r#"{"name":"org.videolan.VLC","source":"/tmp/VLC.flatpak","languages":["*"]}"#,
        )
        .unwrap();
        let entry = with_options.to_package_entry();
        assert_eq!(entry.name(), "org.videolan.VLC");
        let opts = entry.flatpak_options();
        assert_eq!(opts.source.as_deref(), Some("/tmp/VLC.flatpak"));
        assert_eq!(opts.languages, vec!["*".to_string()]);
    }

    #[test]
    fn test_nix_copr_repos_are_loaded() {
        let raw: NixModuleRaw = serde_json::from_str(
            r#"{"copr_repos":["theblackdon/dcli","owner/project"]}"#,
        )
        .unwrap();
        let module = raw.to_nix_module(PathBuf::from("module.nix"));
        assert_eq!(
            module.copr_repos,
            vec!["theblackdon/dcli".to_string(), "owner/project".to_string()]
        );

        let raw: NixConfigRaw = serde_json::from_str(
            r#"{"host":"fedora","copr_repos":["theblackdon/dcli"]}"#,
        )
        .unwrap();
        let config = raw.to_config();
        assert_eq!(config.copr_repos, vec!["theblackdon/dcli".to_string()]);
    }

    #[test]
    fn test_nix_package_entry_flatpak_options() {
        let entry: NixPackageEntry = serde_json::from_str(
            r#"{"name":"org.videolan.VLC","type":"flatpak","remote":"myrepo","languages":["en"]}"#,
        )
        .unwrap();
        let entry = entry.to_package_entry();
        assert_eq!(entry.package_type(), PackageType::Flatpak);
        let opts = entry.flatpak_options();
        assert_eq!(opts.remote.as_deref(), Some("myrepo"));
        assert_eq!(opts.languages, vec!["en".to_string()]);
    }

    #[test]
    fn test_nix_flakes_and_gui_flake_entries_are_loaded() {
        let raw: NixModuleRaw = serde_json::from_str(
            r#"{
                "nix_flakes": {
                    "helium": {
                        "url": "github:amaanq/helium-flake",
                        "rev": "abc123",
                        "follows": {"nixpkgs": "nixpkgs"}
                    }
                },
                "nix_packages": ["helium#default"],
                "nix_gui_packages": [
                    {"name": "helium", "flake": "helium", "package": "default", "wrapper": false}
                ]
            }"#,
        )
        .unwrap();

        let module = raw.to_nix_module(PathBuf::from("module.nix"));
        assert_eq!(module.nix_flakes["helium"].rev.as_deref(), Some("abc123"));
        assert_eq!(
            module.nix_flakes["helium"].follows.get("nixpkgs").map(String::as_str),
            Some("nixpkgs")
        );
        assert!(module
            .packages
            .iter()
            .any(|pkg| pkg.name() == "helium#default"));
        assert_eq!(module.nix_gui_packages[0].flake.as_deref(), Some("helium"));
        assert_eq!(module.nix_gui_packages[0].name, "helium");
    }

    #[test]
    fn test_nix_config_flakes_are_loaded() {
        let raw: NixConfigRaw = serde_json::from_str(
            r#"{
                "host": "fedora",
                "nix_flakes": {
                    "helium": {"url": "github:amaanq/helium-flake"}
                }
            }"#,
        )
        .unwrap();

        let config = raw.to_config();
        assert_eq!(
            config.nix_flakes["helium"].url,
            "github:amaanq/helium-flake"
        );
    }

    #[test]
    fn test_nix_config_allow_unfree_is_loaded() {
        let raw: NixConfigRaw = serde_json::from_str(
            r#"{
                "host": "fedora",
                "nix": {
                    "enabled": true,
                    "nix_profile_enabled": true,
                    "allow_unfree": true
                }
            }"#,
        )
        .unwrap();

        let config = raw.to_config();
        assert!(config.nix.allow_unfree);

        let raw: NixConfigRaw = serde_json::from_str(
            r#"{
                "host": "fedora",
                "nix": {
                    "enabled": true,
                    "nix_profile_enabled": true
                }
            }"#,
        )
        .unwrap();

        let config = raw.to_config();
        assert!(!config.nix.allow_unfree);
    }
}
