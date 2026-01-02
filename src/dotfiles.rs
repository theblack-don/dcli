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

/// Sync dotfiles from all enabled modules
pub fn sync_dotfiles(paths: &ConfigPaths, config: &Config, force: bool, json: bool) -> Result<()> {
    if !json {
        println!();
        println!("{}", "Syncing dotfiles...".blue());
    }

    let home_dir = std::env::var("HOME").context("HOME environment variable not set")?;
    let config_dir = PathBuf::from(&home_dir).join(".config");

    // Ensure .config directory exists
    if !config_dir.exists() {
        fs::create_dir_all(&config_dir).context("Failed to create .config directory")?;
    }

    // Load dotfiles state
    let mut state = load_dotfiles_state(paths)?;
    let mut symlinks_created = 0;
    let mut symlinks_updated = 0;
    let mut symlinks_skipped = 0;
    let mut backups_created = 0;

    // Process each enabled module
    for module_name in &config.enabled_modules {
        // Load the module
        let modules_dir = paths.modules_dir();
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

        // Check if module has a dotfiles directory
        let dotfiles_dir = module.root_dir().join("dotfiles");
        if !dotfiles_dir.exists() || !dotfiles_dir.is_dir() {
            continue;
        }

        // Process each directory in dotfiles/
        for entry in fs::read_dir(&dotfiles_dir).context(format!(
            "Failed to read dotfiles directory: {:?}",
            dotfiles_dir
        ))? {
            let entry = entry?;
            let path = entry.path();

            // Skip non-directories
            if !path.is_dir() {
                continue;
            }

            let dir_name = match path.file_name().and_then(|n| n.to_str()) {
                Some(name) => name,
                None => continue,
            };

            let source = path.clone();
            let target = config_dir.join(dir_name);

            // Check if already backed up
            let already_backed_up = state.backed_up.iter().any(|b| {
                b.target == target.to_string_lossy().to_string() && b.module == *module_name
            });

            // Handle existing target (including broken symlinks)
            // Note: target.exists() returns false for broken symlinks, so we check is_symlink() first
            if target.is_symlink() || target.exists() {
                // Check if it's already a symlink pointing to our source
                if target.is_symlink() {
                    if let Ok(link_target) = fs::read_link(&target) {
                        if link_target == source && !force {
                            // Already correctly linked, skip (unless force is enabled)
                            symlinks_skipped += 1;
                            continue;
                        }
                    }

                    // Symlink exists but points elsewhere (or force is enabled), remove it
                    fs::remove_file(&target)
                        .context(format!("Failed to remove old symlink: {:?}", target))?;
                } else {
                    // Real file/directory exists
                    if !already_backed_up {
                        // Create backup
                        let backup_path = create_backup_path(&target);

                        if !json {
                            println!(
                                "  {} Backing up existing {}: {} -> {}",
                                "↑".yellow(),
                                if target.is_dir() { "directory" } else { "file" },
                                dir_name,
                                backup_path.file_name().unwrap().to_str().unwrap()
                            );
                        }

                        fs::rename(&target, &backup_path).context(format!(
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

                        backups_created += 1;
                    } else {
                        // Already backed up before, just remove
                        if target.is_dir() {
                            fs::remove_dir_all(&target)
                                .context(format!("Failed to remove directory: {:?}", target))?;
                        } else {
                            fs::remove_file(&target)
                                .context(format!("Failed to remove file: {:?}", target))?;
                        }
                    }
                }
            }

            // Create symlink
            unix_fs::symlink(&source, &target).context(format!(
                "Failed to create symlink: {:?} -> {:?}",
                target, source
            ))?;

            if !json {
                println!(
                    "  {} {} -> {}",
                    "→".green(),
                    dir_name,
                    source
                        .strip_prefix(&paths.config_dir)
                        .unwrap_or(&source)
                        .display()
                );
            }

            if already_backed_up {
                symlinks_updated += 1;
            } else {
                symlinks_created += 1;
            }
        }
    }

    // Save updated state
    save_dotfiles_state(paths, &state)?;

    if !json {
        let total_processed =
            symlinks_created + symlinks_updated + symlinks_skipped + backups_created;

        if total_processed > 0 {
            println!();

            // Show actions taken (changes made)
            let mut actions_shown = false;

            if symlinks_created > 0 {
                println!(
                    "  {} {} symlink{} created",
                    "✓".green(),
                    symlinks_created,
                    if symlinks_created == 1 { "" } else { "s" }
                );
                actions_shown = true;
            }

            if symlinks_updated > 0 {
                println!(
                    "  {} {} symlink{} updated",
                    "✓".green(),
                    symlinks_updated,
                    if symlinks_updated == 1 { "" } else { "s" }
                );
                actions_shown = true;
            }

            if backups_created > 0 {
                println!(
                    "  {} {} backup{} created",
                    "✓".green(),
                    backups_created,
                    if backups_created == 1 { "" } else { "s" }
                );
                actions_shown = true;
            }

            // Show status information (dimmed to differentiate from actions)
            if symlinks_skipped > 0 {
                println!(
                    "  {} {} dotfile{} already in sync",
                    "✓".dimmed(),
                    symlinks_skipped,
                    if symlinks_skipped == 1 { "" } else { "s" }
                );
            }

            // Show total summary if any actions were taken OR multiple items exist
            if actions_shown || total_processed > 1 {
                let total_symlinks = symlinks_created + symlinks_updated + symlinks_skipped;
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

    Ok(())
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
