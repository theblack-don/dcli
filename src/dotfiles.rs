use anyhow::{Context, Result};
use colored::*;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::os::unix::fs as unix_fs;
use std::path::{Path, PathBuf};

use crate::config::{load_module, Config, ConfigPaths};

/// State file tracking which dotfiles have been backed up
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DotfilesState {
    /// List of backed up dotfile paths
    #[serde(default)]
    pub backed_up: Vec<BackedUpDotfile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackedUpDotfile {
    /// The target path that was backed up (e.g., ~/.config/hypr)
    pub target: String,

    /// The backup path
    pub backup: String,

    /// Module that owns this dotfile
    pub module: String,

    /// Timestamp of backup
    pub backed_up_at: String,
}

/// Runtime structure for a resolved dotfile (source and target paths)
#[derive(Debug, Clone)]
struct ResolvedDotfile {
    /// Absolute path to source file/directory in the module
    source: PathBuf,

    /// Absolute path to target location in filesystem
    target: PathBuf,

    /// Name of the module that owns this dotfile
    module_name: String,
}

/// Tracks a conflict where multiple modules want to sync to the same target
#[derive(Debug)]
struct DotfileConflict {
    /// The target path that has conflicts
    target: PathBuf,

    /// List of (module_name, source_path) tuples that conflict
    modules: Vec<(String, PathBuf)>,
}

/// Statistics for sync operation
#[derive(Debug, Default)]
struct SyncStats {
    created: usize,
    updated: usize,
    skipped: usize,
    backups: usize,
}

/// Sync dotfiles from all enabled modules using three-phase approach
pub fn sync_dotfiles(paths: &ConfigPaths, config: &Config, force: bool, json: bool) -> Result<()> {
    if !json {
        println!();
        println!("{}", "Syncing dotfiles...".blue());
    }

    // Phase 1: Collect all dotfiles from all enabled modules
    let all_dotfiles = collect_all_dotfiles(paths, config)?;

    // Phase 2: Detect conflicts (errors if found)
    detect_conflicts(&all_dotfiles)?;

    // Phase 3: Perform sync (existing backup/symlink logic)
    perform_sync(paths, &all_dotfiles, force, json)?;

    Ok(())
}

/// Perform the actual sync operation for all dotfiles
fn perform_sync(
    paths: &ConfigPaths,
    dotfiles: &[ResolvedDotfile],
    force: bool,
    json: bool,
) -> Result<()> {
    let home_dir = std::env::var("HOME").context("HOME environment variable not set")?;
    let config_dir = PathBuf::from(&home_dir).join(".config");

    // Ensure .config directory exists
    if !config_dir.exists() {
        fs::create_dir_all(&config_dir).context("Failed to create .config directory")?;
    }

    // Load dotfiles state
    let mut state = load_dotfiles_state(paths)?;
    let mut stats = SyncStats::default();

    // Process each dotfile
    for df in dotfiles {
        sync_single_dotfile(df, &mut state, &mut stats, force, json, paths)?;
    }

    // Save updated state
    save_dotfiles_state(paths, &state)?;

    // Print summary
    if !json {
        print_sync_summary(&stats);
    }

    Ok(())
}

/// Sync a single dotfile (create symlink with backup if needed)
fn sync_single_dotfile(
    df: &ResolvedDotfile,
    state: &mut DotfilesState,
    stats: &mut SyncStats,
    force: bool,
    json: bool,
    paths: &ConfigPaths,
) -> Result<()> {
    let source = &df.source;
    let target = &df.target;
    let module_name = &df.module_name;

    // Ensure parent directory exists
    if let Some(parent) = target.parent() {
        if !parent.exists() {
            fs::create_dir_all(parent)
                .context(format!("Failed to create parent directory: {:?}", parent))?;
        }
    }

    // Get display name for output
    let display_name = target
        .file_name()
        .unwrap_or(target.as_os_str())
        .to_str()
        .unwrap_or("?");

    // Check if already backed up
    let already_backed_up = state
        .backed_up
        .iter()
        .any(|b| b.target == target.to_string_lossy().to_string() && b.module == *module_name);

    // Handle existing target (including broken symlinks)
    // Note: target.exists() returns false for broken symlinks, so we check is_symlink() first
    if target.is_symlink() || target.exists() {
        // Check if it's already a symlink pointing to our source
        if target.is_symlink() {
            if let Ok(link_target) = fs::read_link(target) {
                if link_target == *source && !force {
                    // Already correctly linked, skip (unless force is enabled)
                    stats.skipped += 1;
                    return Ok(());
                }
            }

            // Symlink exists but points elsewhere (or force is enabled), remove it
            fs::remove_file(target)
                .context(format!("Failed to remove old symlink: {:?}", target))?;
        } else {
            // Real file/directory exists
            if !already_backed_up {
                // Create backup
                let backup_path = create_backup_path(target);

                if !json {
                    println!(
                        "  {} Backing up existing {}: {} -> {}",
                        "↑".yellow(),
                        if target.is_dir() { "directory" } else { "file" },
                        display_name,
                        backup_path.file_name().unwrap().to_str().unwrap()
                    );
                }

                fs::rename(target, &backup_path).context(format!(
                    "Failed to backup {:?} to {:?}",
                    target, backup_path
                ))?;

                // Record backup in state
                state.backed_up.push(BackedUpDotfile {
                    target: target.to_string_lossy().to_string(),
                    backup: backup_path.to_string_lossy().to_string(),
                    module: module_name.clone(),
                    backed_up_at: chrono::Utc::now().to_rfc3339(),
                });

                stats.backups += 1;
            } else {
                // Already backed up before, just remove
                if target.is_dir() {
                    fs::remove_dir_all(target)
                        .context(format!("Failed to remove directory: {:?}", target))?;
                } else {
                    fs::remove_file(target)
                        .context(format!("Failed to remove file: {:?}", target))?;
                }
            }
        }
    }

    // Create symlink
    unix_fs::symlink(source, target).context(format!(
        "Failed to create symlink: {:?} -> {:?}",
        target, source
    ))?;

    if !json {
        println!(
            "  {} {} -> {}",
            "→".green(),
            display_name,
            source
                .strip_prefix(&paths.config_dir)
                .unwrap_or(source)
                .display()
        );
    }

    if already_backed_up {
        stats.updated += 1;
    } else {
        stats.created += 1;
    }

    Ok(())
}

/// Print summary of sync operation
fn print_sync_summary(stats: &SyncStats) {
    let total_processed = stats.created + stats.updated + stats.skipped + stats.backups;

    if total_processed > 0 {
        println!();

        // Show actions taken (changes made)
        let mut actions_shown = false;

        if stats.created > 0 {
            println!(
                "  {} {} symlink{} created",
                "✓".green(),
                stats.created,
                if stats.created == 1 { "" } else { "s" }
            );
            actions_shown = true;
        }

        if stats.updated > 0 {
            println!(
                "  {} {} symlink{} updated",
                "✓".green(),
                stats.updated,
                if stats.updated == 1 { "" } else { "s" }
            );
            actions_shown = true;
        }

        if stats.backups > 0 {
            println!(
                "  {} {} backup{} created",
                "✓".green(),
                stats.backups,
                if stats.backups == 1 { "" } else { "s" }
            );
            actions_shown = true;
        }

        // Show status information (dimmed to differentiate from actions)
        if stats.skipped > 0 {
            println!(
                "  {} {} dotfile{} already in sync",
                "✓".dimmed(),
                stats.skipped,
                if stats.skipped == 1 { "" } else { "s" }
            );
        }

        // Show total summary if any actions were taken OR multiple items exist
        if actions_shown || total_processed > 1 {
            let total_symlinks = stats.created + stats.updated + stats.skipped;
            println!(
                "  {} {} total dotfile{} managed",
                "⊙".blue(),
                total_symlinks,
                if total_symlinks == 1 { "" } else { "s" }
            );
        }
    } else {
        // No dotfiles found in any enabled module
        println!("  {} No dotfiles configured", "ℹ".blue());
    }
}

/// Remove dotfile symlinks for modules that are no longer enabled
pub fn prune_dotfiles(paths: &ConfigPaths, config: &Config, json: bool) -> Result<()> {
    let _home_dir = std::env::var("HOME").context("HOME environment variable not set")?;

    // Load dotfiles state
    let mut state = load_dotfiles_state(paths)?;

    // Get set of currently enabled modules
    let enabled_modules: HashSet<&str> =
        config.enabled_modules.iter().map(|s| s.as_str()).collect();

    let mut pruned_count = 0;
    let mut kept_backups: Vec<BackedUpDotfile> = Vec::new();

    // Check each backed up dotfile
    for backed_up in &state.backed_up {
        if !enabled_modules.contains(backed_up.module.as_str()) {
            // Module no longer enabled, remove symlink if it exists
            let target = PathBuf::from(&backed_up.target);

            if target.exists() && target.is_symlink() {
                fs::remove_file(&target)
                    .context(format!("Failed to remove symlink: {:?}", target))?;

                if !json {
                    println!(
                        "  {} Removed symlink: {}",
                        "✗".yellow(),
                        target.file_name().unwrap().to_str().unwrap()
                    );
                }

                pruned_count += 1;
            }

            // Don't keep this backup record
        } else {
            kept_backups.push(backed_up.clone());
        }
    }

    // Update state
    state.backed_up = kept_backups;
    save_dotfiles_state(paths, &state)?;

    if !json && pruned_count > 0 {
        println!(
            "  {} {} dotfile symlink{} pruned",
            "✓".green(),
            pruned_count,
            if pruned_count == 1 { "" } else { "s" }
        );
    }

    Ok(())
}

/// Expand tilde (~) in paths to home directory
fn expand_tilde(path: &str, home_dir: &str) -> Result<PathBuf> {
    if path.starts_with("~/") {
        Ok(PathBuf::from(home_dir).join(&path[2..]))
    } else if path == "~" {
        Ok(PathBuf::from(home_dir))
    } else {
        Ok(PathBuf::from(path))
    }
}

/// Collect dotfiles in automatic mode (legacy behavior - scan dotfiles/ directory)
fn collect_automatic_dotfiles(
    module_root: &Path,
    module_name: &str,
) -> Result<Vec<ResolvedDotfile>> {
    let mut dotfiles = Vec::new();
    let dotfiles_dir = module_root.join("dotfiles");

    if !dotfiles_dir.exists() {
        return Ok(dotfiles);
    }

    let home_dir = std::env::var("HOME").context("HOME not set")?;
    let config_dir = PathBuf::from(&home_dir).join(".config");

    for entry in fs::read_dir(&dotfiles_dir).context(format!(
        "Failed to read dotfiles directory: {:?}",
        dotfiles_dir
    ))? {
        let entry = entry?;
        let path = entry.path();

        if !path.is_dir() {
            continue; // Only directories in automatic mode
        }

        let dir_name = match path.file_name().and_then(|n| n.to_str()) {
            Some(name) => name.to_string(),
            None => continue,
        };

        dotfiles.push(ResolvedDotfile {
            source: path,
            target: config_dir.join(&dir_name),
            module_name: module_name.to_string(),
        });
    }

    Ok(dotfiles)
}

/// Collect dotfiles from explicit dotfiles.yaml configuration
fn collect_explicit_dotfiles(
    module_root: &Path,
    module_name: &str,
    entries: &[crate::config::DotfileEntry],
) -> Result<Vec<ResolvedDotfile>> {
    use crate::config::DotfileEntry;

    let mut dotfiles = Vec::new();
    let home_dir = std::env::var("HOME").context("HOME not set")?;
    let config_dir = PathBuf::from(&home_dir).join(".config");

    for entry in entries {
        let (source_rel, target) = match entry {
            DotfileEntry::Shorthand(name) => {
                // Shorthand: "hypr" → dotfiles/hypr → ~/.config/hypr
                let source_rel = PathBuf::from("dotfiles").join(name);
                let target = config_dir.join(name);
                (source_rel, target)
            }
            DotfileEntry::Explicit {
                source,
                target: target_str,
            } => {
                // Explicit: custom source and target
                let source_rel = PathBuf::from(source);
                let target = expand_tilde(target_str, &home_dir)?;
                (source_rel, target)
            }
        };

        let source_abs = module_root.join(&source_rel);

        // Validate source exists
        if !source_abs.exists() {
            anyhow::bail!(
                "Dotfile source does not exist: {:?} (from module {})",
                source_abs,
                module_name
            );
        }

        dotfiles.push(ResolvedDotfile {
            source: source_abs,
            target,
            module_name: module_name.to_string(),
        });
    }

    Ok(dotfiles)
}

/// Collect all dotfiles from all enabled modules
fn collect_all_dotfiles(paths: &ConfigPaths, config: &Config) -> Result<Vec<ResolvedDotfile>> {
    use crate::config::ModuleStructure;

    let mut all_dotfiles = Vec::new();
    let modules_dir = paths.modules_dir();

    for module_name in &config.enabled_modules {
        // Load the module
        let module_file = modules_dir.join(format!("{}.yaml", module_name));
        let module_dir = modules_dir.join(module_name);

        let module_path = if module_dir.exists() && module_dir.join("module.yaml").exists() {
            module_dir
        } else if module_file.exists() {
            // Legacy modules don't have dotfiles
            continue;
        } else {
            continue;
        };

        let module = match load_module(&module_path) {
            Ok(m) => m,
            Err(_) => continue,
        };

        // Only directory modules can have dotfiles
        if !module.is_directory() {
            continue;
        }

        let module_root = module.root_dir();

        // Determine mode: explicit dotfiles.yaml, automatic, or legacy
        if let ModuleStructure::Directory(dir_module) = &module {
            if let Some(dotfiles_config) = &dir_module.manifest.dotfiles_config {
                if dotfiles_config.automatic {
                    // Automatic mode: scan dotfiles/ dir
                    all_dotfiles.extend(collect_automatic_dotfiles(&module_root, module_name)?);
                } else {
                    // Explicit mode: process dotfiles list
                    all_dotfiles.extend(collect_explicit_dotfiles(
                        &module_root,
                        module_name,
                        &dotfiles_config.dotfiles,
                    )?);
                }
            } else {
                // Legacy mode: check for dotfiles/ directory
                let dotfiles_dir = module_root.join("dotfiles");
                if dotfiles_dir.exists() && dotfiles_dir.is_dir() {
                    all_dotfiles.extend(collect_automatic_dotfiles(&module_root, module_name)?);
                }
            }
        }
    }

    Ok(all_dotfiles)
}

/// Detect conflicts where multiple modules want to sync to the same target
fn detect_conflicts(dotfiles: &[ResolvedDotfile]) -> Result<()> {
    use std::collections::HashMap;

    let mut target_map: HashMap<PathBuf, Vec<(String, PathBuf)>> = HashMap::new();

    // Build map of target → [(module, source), ...]
    for df in dotfiles {
        target_map
            .entry(df.target.clone())
            .or_insert_with(Vec::new)
            .push((df.module_name.clone(), df.source.clone()));
    }

    // Find conflicts (target with multiple sources)
    let conflicts: Vec<DotfileConflict> = target_map
        .into_iter()
        .filter(|(_, sources)| sources.len() > 1)
        .map(|(target, modules)| DotfileConflict { target, modules })
        .collect();

    if !conflicts.is_empty() {
        // Format error message with colored output
        eprintln!("{}", "Dotfile conflicts detected:".red().bold());
        eprintln!();

        for conflict in &conflicts {
            eprintln!(
                "  {}: {}",
                "Target".bold(),
                conflict.target.display().to_string().red()
            );
            eprintln!("  {}:", "Conflicting modules".bold());
            for (module, source) in &conflict.modules {
                eprintln!("    - {} (source: {})", module.yellow(), source.display());
            }
            eprintln!();
        }

        eprintln!(
            "{}: Update dotfiles.yaml in conflicting modules to use different target paths.",
            "Resolution".green().bold()
);

        anyhow::bail!("Dotfile conflicts must be resolved before syncing");
    }

    Ok(())
}

/// Create a backup path with timestamp
fn create_backup_path(original: &Path) -> PathBuf {
    let timestamp = chrono::Local::now().format("%Y%m%d_%H%M%S");
    let parent = original.parent().unwrap_or(Path::new("."));
    let name = original.file_name().unwrap().to_str().unwrap();
    parent.join(format!("{}.backup.{}", name, timestamp))
}

/// Load dotfiles state from file
fn load_dotfiles_state(paths: &ConfigPaths) -> Result<DotfilesState> {
    let state_file = paths.state_dir.join("dotfiles-state.yaml");

    if !state_file.exists() {
        return Ok(DotfilesState::default());
    }

    let content = fs::read_to_string(&state_file).context("Failed to read dotfiles state file")?;

    let state: DotfilesState =
        serde_yaml::from_str(&content).context("Failed to parse dotfiles state file")?;

    Ok(state)
}

/// Save dotfiles state to file
fn save_dotfiles_state(paths: &ConfigPaths, state: &DotfilesState) -> Result<()> {
    // Ensure state directory exists
    fs::create_dir_all(&paths.state_dir).context("Failed to create state directory")?;

    let state_file = paths.state_dir.join("dotfiles-state.yaml");

    let yaml = serde_yaml::to_string(state).context("Failed to serialize dotfiles state")?;

    fs::write(&state_file, yaml).context("Failed to write dotfiles state file")?;

    Ok(())
}
