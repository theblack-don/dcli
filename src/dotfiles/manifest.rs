use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::config::{load_module, Config, ConfigPaths, ModuleStructure};

/// How a dotfile entry is materialized in the target tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DotfileMode {
    Link,
    Tree,
    Copy,
}

impl Default for DotfileMode {
    fn default() -> Self {
        Self::Link
    }
}

impl DotfileMode {
    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "link" => Ok(Self::Link),
            "tree" => Ok(Self::Tree),
            "copy" => Ok(Self::Copy),
            other => anyhow::bail!(
                "unknown dotfile mode '{}' (expected link, tree, or copy)",
                other
            ),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Link => "link",
            Self::Tree => "tree",
            Self::Copy => "copy",
        }
    }
}

/// What to do when a real file or directory already exists at a target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OnConflict {
    Backup,
    Abort,
}

impl Default for OnConflict {
    fn default() -> Self {
        Self::Backup
    }
}

impl OnConflict {
    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "backup" => Ok(Self::Backup),
            "abort" => Ok(Self::Abort),
            other => anyhow::bail!(
                "unknown dotfile on_conflict '{}' (expected backup or abort)",
                other
            ),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Backup => "backup",
            Self::Abort => "abort",
        }
    }
}

/// A dotfile mapping with normalized absolute paths.
#[derive(Debug, Clone)]
pub struct ResolvedDotfile {
    /// Canonical source path inside the module.
    pub source: PathBuf,

    /// Absolute, symlink-resolved target path.
    pub target: PathBuf,

    /// Absolute target before resolving symlinked ancestors, used for overlap
    /// checks so nested targets are caught even when a parent link exists.
    pub declared_target: PathBuf,

    /// Module that owns this dotfile.
    pub module: String,

    /// Canonical module root.
    pub module_root: PathBuf,

    pub mode: DotfileMode,

    pub ignore: Vec<String>,

    pub on_conflict: OnConflict,
}

/// Result of collecting and validating all dotfile mappings.
#[derive(Debug, Default)]
pub struct Manifest {
    pub entries: Vec<ResolvedDotfile>,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

impl Manifest {
    pub fn is_valid(&self) -> bool {
        self.errors.is_empty()
    }
}

/// Explicit inputs for manifest collection, useful for testing without env vars.
pub struct ManifestPaths<'a> {
    pub modules_dir: &'a Path,
    pub home: &'a Path,
    pub enabled_modules: &'a [String],
}

/// Load the dotfile manifest for the active configuration.
pub fn load_manifest(paths: &ConfigPaths, config: &Config) -> Result<Manifest> {
    let home = canonical_home()?;
    let modules_dir = paths.modules_dir();
    Ok(load_manifest_with(ManifestPaths {
        modules_dir: &modules_dir,
        home: &home,
        enabled_modules: &config.enabled_modules,
    }))
}

pub fn home_dir() -> Result<PathBuf> {
    let home = std::env::var("HOME").context("HOME environment variable not set")?;
    Ok(PathBuf::from(home))
}

pub fn canonical_home() -> Result<PathBuf> {
    let home = home_dir()?;
    Ok(fs::canonicalize(&home).unwrap_or(home))
}

/// Collect dotfiles from all enabled modules and validate the result.
///
/// Errors are collected rather than returned early so one run reports every
/// problem before anything is mutated.
pub fn load_manifest_with(inputs: ManifestPaths<'_>) -> Manifest {
    let mut manifest = Manifest::default();

    let home = fs::canonicalize(inputs.home).unwrap_or_else(|_| normalize_lexical(inputs.home));
    let modules_dir = fs::canonicalize(inputs.modules_dir)
        .unwrap_or_else(|_| normalize_lexical(inputs.modules_dir));
    let auto_config_dir = normalize_lexical(&home.join(".config"));

    for module_name in inputs.enabled_modules {
        let module_dir = modules_dir.join(module_name.as_str());
        let has_manifest = module_dir.join("module.yaml").exists()
            || module_dir.join("module.lua").exists()
            || module_dir.join("module.nix").exists();
        if !module_dir.is_dir() || !has_manifest {
            // Legacy single-file modules do not support dotfiles.
            continue;
        }

        let module = match load_module(&module_dir) {
            Ok(module) => module,
            Err(_) => continue,
        };

        let ModuleStructure::Directory(dir_module) = &module else {
            continue;
        };

        let module_root = match fs::canonicalize(&dir_module.root) {
            Ok(root) => root,
            Err(err) => {
                manifest.errors.push(format!(
                    "Module '{}': cannot resolve module root {:?}: {}",
                    module_name, dir_module.root, err
                ));
                continue;
            }
        };

        let mut explicit = Vec::new();
        if !dir_module.manifest.dotfiles.is_empty() {
            collect_explicit_dotfiles(
                &module_root,
                module_name,
                &home,
                &dir_module.manifest.dotfiles,
                &mut explicit,
                &mut manifest.errors,
                &mut manifest.warnings,
            );
        }

        let mut automatic = Vec::new();
        if dir_module.manifest.dotfiles_sync == Some(true) {
            collect_automatic_dotfiles(
                &module_root,
                module_name,
                &auto_config_dir,
                &mut automatic,
                &mut manifest.errors,
            );
        }

        let explicit_targets: HashSet<PathBuf> =
            explicit.iter().map(|df| df.target.clone()).collect();
        for auto_df in &automatic {
            if explicit_targets.contains(&auto_df.target) {
                manifest.errors.push(format!(
                    "Module '{}': target {} is defined by both dotfiles_sync and an explicit dotfiles entry",
                    module_name,
                    auto_df.target.display()
                ));
            }
        }

        manifest.entries.extend(explicit);
        manifest.entries.extend(automatic);
    }

    validate_entries(&mut manifest, &home, &modules_dir);

    // Keep error order stable and free of duplicates.
    let mut seen = HashSet::new();
    manifest.errors.retain(|error| seen.insert(error.clone()));

    manifest
}

fn collect_explicit_dotfiles(
    module_root: &Path,
    module_name: &str,
    home: &Path,
    entries: &[crate::config::DotfileEntry],
    dotfiles: &mut Vec<ResolvedDotfile>,
    errors: &mut Vec<String>,
    warnings: &mut Vec<String>,
) {
    for entry in entries {
        let mode = match entry.mode.as_deref() {
            Some(value) => match DotfileMode::parse(value) {
                Ok(mode) => mode,
                Err(err) => {
                    errors.push(format!(
                        "Module '{}': {} (source {}, target {})",
                        module_name,
                        entry.source,
                        entry.target
                    ));
                    continue;
                }
            },
            None => DotfileMode::Link,
        };

        let source_abs = module_root.join(&entry.source);
        let source = match fs::canonicalize(&source_abs) {
            Ok(source) => source,
            Err(_) if mode == DotfileMode::Copy => {
                warnings.push(format!(
                    "Module '{}': copy source does not exist yet: {} (target {}); run 'dcli dotfiles adopt {}'",
                    module_name,
                    source_abs.display(),
                    entry.target,
                    entry.target
                ));
                normalize_lexical(&source_abs)
            }
            Err(err) => {
                errors.push(format!(
                    "Module '{}': dotfile source does not exist: {} (target {}): {}",
                    module_name,
                    source_abs.display(),
                    entry.target,
                    err
                ));
                continue;
            }
        };

        let target = match resolve_target(&entry.target, home) {
            Ok(target) => target,
            Err(err) => {
                errors.push(format!(
                    "Module '{}': invalid target '{}' for source {}: {}",
                    module_name,
                    entry.target,
                    source.display(),
                    err
                ));
                continue;
            }
        };
        let declared_target = match absolute_target(&entry.target, home) {
            Ok(target) => target,
            Err(_) => target.clone(),
        };

        let on_conflict = match entry.on_conflict.as_deref() {
            Some(value) => match OnConflict::parse(value) {
                Ok(policy) => policy,
                Err(err) => {
                    errors.push(format!(
                        "Module '{}': {} (source {}, target {})",
                        module_name,
                        err,
                        source.display(),
                        target.display()
                    ));
                    continue;
                }
            },
            None => OnConflict::Backup,
        };

        if mode == DotfileMode::Copy && source.is_dir() {
            errors.push(format!(
                "Module '{}': copy mode requires a file source, but {} is a directory (target {})",
                module_name,
                source.display(),
                target.display()
            ));
            continue;
        }

        if mode == DotfileMode::Tree && !source.is_dir() {
            errors.push(format!(
                "Module '{}': tree mode requires a directory source, but {} is a file (target {})",
                module_name,
                source.display(),
                target.display()
            ));
            continue;
        }

        for pattern in &entry.ignore {
            if let Err(err) = glob::Pattern::new(pattern) {
                log::warn!(
                    "Module '{}': invalid ignore glob '{}': {}",
                    module_name,
                    pattern,
                    err
                );
            }
        }

        dotfiles.push(ResolvedDotfile {
            source,
            target,
            declared_target,
            module: module_name.to_string(),
            module_root: module_root.to_path_buf(),
            mode,
            ignore: entry.ignore.clone(),
            on_conflict,
        });
    }
}

fn collect_automatic_dotfiles(
    module_root: &Path,
    module_name: &str,
    config_dir: &Path,
    dotfiles: &mut Vec<ResolvedDotfile>,
    errors: &mut Vec<String>,
) {
    let dotfiles_dir = module_root.join("dotfiles");
    if !dotfiles_dir.is_dir() {
        return;
    }

    let read_dir = match fs::read_dir(&dotfiles_dir) {
        Ok(read_dir) => read_dir,
        Err(err) => {
            errors.push(format!(
                "Module '{}': cannot read dotfiles directory {}: {}",
                module_name,
                dotfiles_dir.display(),
                err
            ));
            return;
        }
    };

    for entry in read_dir {
        let entry = match entry {
            Ok(entry) => entry,
            Err(err) => {
                errors.push(format!(
                    "Module '{}': cannot read an entry in {}: {}",
                    module_name,
                    dotfiles_dir.display(),
                    err
                ));
                continue;
            }
        };
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };

        let source = match fs::canonicalize(&path) {
            Ok(source) => source,
            Err(err) => {
                errors.push(format!(
                    "Module '{}': dotfile source does not exist: {}: {}",
                    module_name,
                    path.display(),
                    err
                ));
                continue;
            }
        };

        let declared_target = normalize_lexical(&config_dir.join(name));
        let target = resolve_ancestors(&declared_target);

        dotfiles.push(ResolvedDotfile {
            source,
            target,
            declared_target,
            module: module_name.to_string(),
            module_root: module_root.to_path_buf(),
            mode: DotfileMode::Link,
            ignore: Vec::new(),
            on_conflict: OnConflict::Backup,
        });
    }
}

/// Validate cross-entry invariants that must hold before any mutation.
fn validate_entries(manifest: &mut Manifest, home: &Path, modules_dir: &Path) {
    for entry in &manifest.entries {
        if entry.target == home {
            manifest.errors.push(format!(
                "Module '{}': target {} is HOME itself (source {})",
                entry.module,
                entry.target.display(),
                entry.source.display()
            ));
            continue;
        }

        if !is_within(&entry.target, home) {
            manifest.errors.push(format!(
                "Module '{}': target {} is outside HOME (source {})",
                entry.module,
                entry.target.display(),
                entry.source.display()
            ));
        }

        if is_within(&entry.target, modules_dir) {
            manifest.errors.push(format!(
                "Module '{}': target {} resolves inside the dcli modules directory; refusing a self-referential link (source {})",
                entry.module,
                entry.target.display(),
                entry.source.display()
            ));
        }

        if entry.target == entry.source
            || is_within(&entry.target, &entry.source)
            || is_within(&entry.source, &entry.target)
        {
            manifest.errors.push(format!(
                "Module '{}': source and target alias each other: {} <-> {}",
                entry.module,
                entry.source.display(),
                entry.target.display()
            ));
        }
    }

    let mut by_target: HashMap<PathBuf, Vec<(String, PathBuf)>> = HashMap::new();
    for entry in &manifest.entries {
        by_target
            .entry(entry.declared_target.clone())
            .or_default()
            .push((entry.module.clone(), entry.source.clone()));
    }
    for (target, owners) in &by_target {
        if owners.len() > 1 {
            let list = owners
                .iter()
                .map(|(module, source)| format!("{} ({})", module, source.display()))
                .collect::<Vec<_>>()
                .join(", ");
            manifest.errors.push(format!(
                "Target {} is claimed by multiple entries: {}",
                target.display(),
                list
            ));
        }
    }

    for i in 0..manifest.entries.len() {
        for j in (i + 1)..manifest.entries.len() {
            let a = &manifest.entries[i];
            let b = &manifest.entries[j];
            if a.declared_target == b.declared_target {
                continue;
            }
            if is_within(&b.declared_target, &a.declared_target)
                || is_within(&a.declared_target, &b.declared_target)
            {
                let (parent, child) = if is_within(&b.declared_target, &a.declared_target) {
                    (a, b)
                } else {
                    (b, a)
                };
                manifest.errors.push(format!(
                    "Overlapping targets: {} ({}, source {}) contains {} ({}, source {}); nested dotfile targets are not supported",
                    parent.declared_target.display(),
                    parent.module,
                    parent.source.display(),
                    child.declared_target.display(),
                    child.module,
                    child.source.display()
                ));
            }
        }
    }

    // A target that resolves inside any module source would make dcli link a
    // directory into itself once the parent link exists.
    for (i, entry) in manifest.entries.iter().enumerate() {
        for (j, other) in manifest.entries.iter().enumerate() {
            if i == j {
                continue;
            }
            if is_within(&entry.target, &other.source)
                || is_within(&other.source, &entry.target)
            {
                manifest.errors.push(format!(
                    "Module '{}': target {} aliases source of module '{}' ({}); refusing self-referential link",
                    entry.module,
                    entry.target.display(),
                    other.module,
                    other.source.display()
                ));
            }
        }
    }
}

/// Validate a module's dotfile entries for `validate_module` and sync preflight.
pub fn validate_entries_for_module(
    module_root: &Path,
    dotfiles: &[crate::config::DotfileEntry],
    dotfiles_sync: bool,
) -> (Vec<String>, Vec<String>) {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    let home = match home_dir() {
        Ok(home) => fs::canonicalize(&home).unwrap_or_else(|_| normalize_lexical(&home)),
        Err(_) => return (errors, warnings),
    };
    let config_dir = home.join(".config");
    let module_root = fs::canonicalize(module_root)
        .unwrap_or_else(|_| normalize_lexical(module_root));

    let mut targets = Vec::new();
    let mut resolved = Vec::new();
    for entry in dotfiles {
        let mode = match entry.mode.as_deref() {
            Some(value) => match DotfileMode::parse(value) {
                Ok(mode) => Some(mode),
                Err(err) => {
                    errors.push(format!(
                        "{} (source {}, target {})",
                        err, entry.source, entry.target
                    ));
                    continue;
                }
            },
            None => None,
        };

        let source_abs = module_root.join(&entry.source);
        let source = match fs::canonicalize(&source_abs) {
            Ok(source) => source,
            Err(_) if mode == Some(DotfileMode::Copy) => {
                warnings.push(format!(
                    "copy source does not exist yet: {} (target {}); run 'dcli dotfiles adopt {}'",
                    source_abs.display(),
                    entry.target,
                    entry.target
                ));
                normalize_lexical(&source_abs)
            }
            Err(_) => {
                errors.push(format!(
                    "dotfile source not found: {} (target {})",
                    source_abs.display(),
                    entry.target
                ));
                continue;
            }
        };

        let target = match resolve_target(&entry.target, &home) {
            Ok(target) => target,
            Err(err) => {
                errors.push(format!(
                    "invalid dotfile target '{}' (source {}): {}",
                    entry.target,
                    source.display(),
                    err
                ));
                continue;
            }
        };
        let declared_target = match absolute_target(&entry.target, &home) {
            Ok(target) => target,
            Err(_) => target.clone(),
        };

        if !is_within(&target, &home) {
            errors.push(format!(
                "dotfile target is outside HOME: {} (source {})",
                target.display(),
                source.display()
            ));
        }

        if is_within(&target, &module_root) {
            errors.push(format!(
                "dotfile target resolves inside the module directory: {} (source {})",
                target.display(),
                source.display()
            ));
        }

        if target == source
            || is_within(&target, &source)
            || is_within(&source, &target)
        {
            errors.push(format!(
                "dotfile source and target alias each other: {} <-> {}",
                source.display(),
                target.display()
            ));
        }

        match mode {
            Some(DotfileMode::Copy) if source.is_dir() => errors.push(format!(
                "copy mode requires a file source: {} (target {})",
                source.display(),
                target.display()
            )),
            Some(DotfileMode::Tree) if !source.is_dir() => errors.push(format!(
                "tree mode requires a directory source: {} (target {})",
                source.display(),
                target.display()
            )),
            _ => {}
        }

        if let Some(policy) = &entry.on_conflict {
            if let Err(err) = OnConflict::parse(policy) {
                errors.push(format!(
                    "{} (source {}, target {})",
                    err,
                    source.display(),
                    target.display()
                ));
            }
        }

        for pattern in &entry.ignore {
            if let Err(err) = glob::Pattern::new(pattern) {
                warnings.push(format!("invalid ignore glob '{}': {}", pattern, err));
            }
        }

        targets.push((declared_target, source.clone()));
        resolved.push((target, source));
    }

    for i in 0..resolved.len() {
        for j in 0..resolved.len() {
            if i == j {
                continue;
            }
            let (target, _) = &resolved[i];
            let (_, other_source) = &resolved[j];
            if is_within(target, other_source) || is_within(other_source, target) {
                errors.push(format!(
                    "dotfile target {} aliases source {}; refusing self-referential link",
                    target.display(),
                    other_source.display()
                ));
            }
        }
    }

    for i in 0..targets.len() {
        for j in (i + 1)..targets.len() {
            let (a_target, a_source) = &targets[i];
            let (b_target, b_source) = &targets[j];
            if a_target == b_target {
                errors.push(format!(
                    "duplicate dotfile target: {} ({} and {})",
                    a_target.display(),
                    a_source.display(),
                    b_source.display()
                ));
            } else if is_within(b_target, a_target) || is_within(a_target, b_target) {
                errors.push(format!(
                    "overlapping dotfile targets: {} and {}",
                    a_target.display(),
                    b_target.display()
                ));
            }
        }
    }

    if dotfiles_sync {
        let dotfiles_dir = module_root.join("dotfiles");
        if let Ok(read_dir) = fs::read_dir(&dotfiles_dir) {
            for entry in read_dir.filter_map(|entry| entry.ok()) {
                let Some(name) = entry.file_name().to_str().map(|name| name.to_string()) else {
                    continue;
                };
                let auto_target = absolute_target(&config_dir.join(&name).to_string_lossy(), &home)
                    .unwrap_or_else(|_| config_dir.join(&name));
                for (explicit_target, _) in &targets {
                    if auto_target == *explicit_target {
                        errors.push(format!(
                            "target {} is defined by both dotfiles_sync and dotfiles",
                            auto_target.display()
                        ));
                    } else if is_within(&auto_target, explicit_target)
                        || is_within(explicit_target, &auto_target)
                    {
                        errors.push(format!(
                            "dotfiles_sync target {} overlaps explicit target {}",
                            auto_target.display(),
                            explicit_target.display()
                        ));
                    }
                }
            }
        }
    }

    (errors, warnings)
}

/// Expand and absolutize a target without touching the filesystem.
pub fn absolute_target(raw: &str, home: &Path) -> Result<PathBuf> {
    let expanded = expand_tilde(raw, home)?;
    let absolute = if expanded.is_absolute() {
        expanded
    } else {
        home.join(expanded)
    };
    Ok(normalize_lexical(&absolute))
}

/// Expand a target expression (`~`, `~/...`, absolute, or relative) and
/// resolve symlinked ancestors so comparisons use filesystem identity. The
/// final component is left untouched: an existing target symlink must remain
/// visible to the planner instead of being resolved to its source.
pub fn resolve_target(raw: &str, home: &Path) -> Result<PathBuf> {
    Ok(resolve_ancestors(&absolute_target(raw, home)?))
}

/// Resolve symlinks in every path component except the final one.
pub fn resolve_ancestors(path: &Path) -> PathBuf {
    let parent = path.parent().unwrap_or_else(|| Path::new("/"));
    let resolved_parent = resolve_symlink_ancestors(parent);
    match path.file_name() {
        Some(name) => resolved_parent.join(name),
        None => resolved_parent,
    }
}

pub fn expand_tilde(path: &str, home: &Path) -> Result<PathBuf> {
    if path == "~" {
        Ok(home.to_path_buf())
    } else if let Some(rest) = path.strip_prefix("~/") {
        Ok(home.join(rest))
    } else if path.starts_with('~') {
        anyhow::bail!("only '~' and '~/...' are supported for home expansion")
    } else {
        Ok(PathBuf::from(path))
    }
}

/// Lexically normalize an absolute path (`.`, `..`) without touching the filesystem.
pub fn normalize_lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::RootDir | Component::Prefix(_) => out.push("/"),
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(part) => out.push(part),
        }
    }
    out
}

/// Resolve existing symlink ancestors, but keep dangling links and links to
/// non-directories in place so the planner can classify them as blockers.
pub fn resolve_symlink_ancestors(path: &Path) -> PathBuf {
    let mut current = PathBuf::new();
    let mut resolved = PathBuf::new();

    for component in path.components() {
        match component {
            Component::RootDir | Component::Prefix(_) => {
                current.push("/");
                resolved.push("/");
            }
            Component::Normal(part) => {
                current.push(part);
                match fs::symlink_metadata(&current) {
                    Ok(meta) if meta.file_type().is_symlink() => match fs::canonicalize(&current) {
                        Ok(canonical) if canonical.is_dir() => resolved = canonical,
                        _ => resolved.push(part),
                    },
                    _ => resolved.push(part),
                }
            }
            Component::CurDir => {}
            Component::ParentDir => {
                current.pop();
                resolved.pop();
            }
        }
    }

    resolved
}

/// True when `child` is `parent` or lives below it.
pub fn is_within(child: &Path, parent: &Path) -> bool {
    child.starts_with(parent)
}

/// Read a symlink's destination and normalize it lexically.
pub fn symlink_destination(link: &Path) -> Option<PathBuf> {
    let destination = fs::read_link(link).ok()?;
    let absolute = if destination.is_absolute() {
        destination
    } else {
        link.parent()?.join(destination)
    };
    Some(normalize_lexical(&absolute))
}

/// Read a symlink's real destination when it resolves, else its lexical one.
pub fn symlink_destination_real(link: &Path) -> Option<PathBuf> {
    fs::canonicalize(link)
        .ok()
        .or_else(|| symlink_destination(link))
}
