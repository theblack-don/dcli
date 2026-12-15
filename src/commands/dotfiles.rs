use anyhow::Result;
use clap::Subcommand;
use colored::*;
use std::collections::HashSet;
use std::fs;
use std::path::Path;

use crate::config::{load_config, Config, ConfigPaths};
use crate::dotfiles::backup;
use crate::dotfiles::manifest::DotfileMode;
use crate::dotfiles::plan::ActionKind;
use crate::dotfiles::state;
use crate::dotfiles::{self, ApplyOptions, ApplyReport, PlanOptions};

#[derive(Subcommand)]
pub enum DotfilesAction {
    /// Show whether live dotfiles match the configuration
    Status {
        /// Exit 1 when drift or conflicts are found
        #[arg(long)]
        exit_code: bool,
    },

    /// Show expected versus live dotfile state
    Diff,

    /// Create or update dotfile links
    Apply {
        /// Preview the plan without touching the filesystem
        #[arg(short, long)]
        dry_run: bool,

        /// Replace foreign links and local copy changes
        #[arg(long)]
        force: bool,

        /// Refuse to move real paths instead of backing them up
        #[arg(long)]
        no_backup: bool,

        /// Adopt existing symlinks that point into the config modules directory
        #[arg(long)]
        adopt_links: bool,
    },

    /// Adopt a live path into dcli management
    Adopt {
        /// Target path (for example ~/.config/foo)
        target: String,
    },

    /// Remove dotfile-owned links
    Unlink {
        /// Targets to unlink (default: every managed target)
        targets: Vec<String>,

        /// Restore the newest backup for each removed target
        #[arg(long)]
        restore_backup: bool,
    },

    /// List and restore backups
    Restore {
        /// List recorded backups
        #[arg(long)]
        list: bool,

        /// Replace a target that changed since the backup
        #[arg(long)]
        force: bool,

        /// Backup id or target path
        backup_id: Option<String>,
    },

    /// Check state, links, and backups; optionally repair them
    Doctor {
        /// Repair links and drop stale records
        #[arg(long)]
        fix: bool,

        /// Import sibling *.backup.* files into the backup list
        #[arg(long)]
        import_legacy_backups: bool,
    },

    /// List managed dotfiles from state
    List,
}

pub fn run(paths: &ConfigPaths, action: DotfilesAction, json: bool) -> Result<i32> {
    match action {
        DotfilesAction::Status { exit_code } => {
            let config = load_config(paths)?;
            let report = build_status(paths, &config)?;
            print_status(&report, json)?;
            if !report.errors.is_empty() {
                return Ok(2);
            }
            if exit_code && report.drift {
                return Ok(1);
            }
            Ok(0)
        }
        DotfilesAction::Diff => {
            let config = load_config(paths)?;
            let report = build_status(paths, &config)?;
            print_diff(&report, json)?;
            if !report.errors.is_empty() {
                return Ok(2);
            }
            if report.drift {
                return Ok(1);
            }
            Ok(0)
        }
        DotfilesAction::Apply {
            dry_run,
            force,
            no_backup,
            adopt_links,
        } => {
            let config = load_config(paths)?;
            let options = ApplyOptions {
                force,
                no_backup,
                adopt_links,
                dry_run,
            };
            let report = dotfiles::apply_dotfiles(paths, &config, &options, json)?;
            if json && (!dry_run || !report.errors.is_empty()) {
                print_apply_json(&report, dry_run)?;
            }

            if !report.errors.is_empty() {
                return Ok(2);
            }
            if !report.conflicts.is_empty() || (dry_run && report.has_changes()) {
                return Ok(1);
            }
            Ok(0)
        }
        DotfilesAction::Adopt { target } => {
            let config = load_config(paths)?;
            let outcome = dotfiles::adopt_dotfile(paths, &config, &target)?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "target": outcome.target.to_string_lossy(),
                        "source": outcome.source.to_string_lossy(),
                        "mode": outcome.mode.as_str(),
                        "hash": outcome.hash,
                    }))?
                );
            } else {
                println!(
                    "  {} Adopted {} ({})",
                    "✓".green(),
                    outcome.target.display(),
                    outcome.mode.as_str()
                );
            }
            Ok(0)
        }
        DotfilesAction::Unlink {
            targets,
            restore_backup,
        } => {
            let report = dotfiles::unlink_dotfiles(paths, &targets, restore_backup)?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "removed": &report.removed,
                        "skipped": &report.skipped,
                        "restored": &report.restored,
                    }))?
                );
            } else {
                for target in &report.removed {
                    println!("  {} Unlinked {}", "✓".green(), target);
                }
                for target in &report.restored {
                    println!("  {} Restored backup for {}", "✓".green(), target);
                }
                for target in &report.skipped {
                    println!(
                        "  {} Left {} alone: it is no longer a dotfile-owned link",
                        "!".yellow(),
                        target
                    );
                }
            }
            if report.skipped.is_empty() {
                Ok(0)
            } else {
                Ok(1)
            }
        }
        DotfilesAction::Restore {
            list,
            force,
            backup_id,
        } => {
            if list {
                let backups = dotfiles::list_backups(paths)?;
                if json {
                    let rows: Vec<serde_json::Value> = backups
                        .iter()
                        .map(|(id, record)| {
                            serde_json::json!({
                                "id": id,
                                "target": &record.target,
                                "path": &record.path,
                                "module": &record.module,
                                "created_at": &record.created_at,
                                "legacy": record.legacy,
                            })
                        })
                        .collect();
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&serde_json::json!({ "backups": rows }))?
                    );
                } else if backups.is_empty() {
                    println!("  {} No dotfile backups recorded", "ℹ".blue());
                } else {
                    for (id, record) in backups {
                        println!(
                            "  {} {} (module: {}, {}){}",
                            id.as_str().cyan(),
                            record.target,
                            record.module,
                            record.created_at,
                            if record.legacy { " [legacy]" } else { "" }
                        );
                    }
                }
                return Ok(0);
            }

            let Some(backup_id) = backup_id else {
                anyhow::bail!("Pass --list or a backup id to restore");
            };
            let report = dotfiles::restore_backup(paths, &backup_id, force)?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "restored": report.restored,
                    }))?
                );
            } else {
                for target in &report.restored {
                    println!("  {} Restored {}", "✓".green(), target);
                }
            }
            Ok(0)
        }
        DotfilesAction::Doctor {
            fix,
            import_legacy_backups,
        } => {
            let config = load_config(paths)?;
            let report = dotfiles::doctor_dotfiles(paths, &config, fix, import_legacy_backups)?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "issues": &report.issues,
                        "warnings": &report.warnings,
                        "fixed": &report.fixed,
                        "imported": report.imported,
                    }))?
                );
            } else {
                for warning in &report.warnings {
                    println!("  {} {}", "⚠".yellow(), warning);
                }
                for issue in &report.issues {
                    println!("  {} {}", "✗".red(), issue);
                }
                for fixed in &report.fixed {
                    println!("  {} Fixed: {}", "✓".green(), fixed);
                }
                if report.imported > 0 {
                    println!(
                        "  {} Imported {} legacy backup record(s)",
                        "✓".green(),
                        report.imported
                    );
                }
                if report.issues.is_empty() {
                    println!("  {} Dotfiles are healthy", "✓".green());
                }
            }
            if report.issues.is_empty() {
                Ok(0)
            } else {
                Ok(1)
            }
        }
        DotfilesAction::List => {
            let state = state::load_state(paths)?;
            if json {
                let managed: Vec<serde_json::Value> = state
                    .managed
                    .iter()
                    .map(|entry| {
                        serde_json::json!({
                            "target": &entry.target,
                            "source": &entry.source,
                            "mode": &entry.mode,
                            "module": &entry.module,
                            "linked_at": &entry.linked_at,
                            "hash": &entry.hash,
                        })
                    })
                    .collect();
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({ "managed": managed }))?
                );
            } else if state.managed.is_empty() {
                println!("  {} No managed dotfiles recorded", "ℹ".blue());
            } else {
                for entry in &state.managed {
                    println!(
                        "  {} {} -> {} ({}, {})",
                        "•".blue(),
                        entry.target,
                        entry.source,
                        entry.mode,
                        entry.module
                    );
                }
            }
            Ok(0)
        }
    }
}

/// Status used by `dcli config restore` before re-applying dotfiles.
pub fn print_status_summary(paths: &ConfigPaths, config: &Config, json: bool) -> Result<()> {
    let report = build_status(paths, config)?;
    print_status(&report, json)
}

#[derive(Debug, Clone)]
pub struct StatusEntry {
    pub target: String,
    pub source: String,
    pub module: String,
    pub mode: String,
    pub status: String,
    pub detail: String,
    pub expected: String,
    pub actual: String,
}

#[derive(Debug, Clone)]
pub struct BackupRow {
    pub id: String,
    pub target: String,
    pub path: String,
    pub module: String,
    pub created_at: String,
    pub legacy: bool,
}

#[derive(Debug, Default)]
pub struct StatusReport {
    pub entries: Vec<StatusEntry>,
    pub orphans: Vec<StatusEntry>,
    pub backups: Vec<BackupRow>,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub drift: bool,
}

fn build_status(paths: &ConfigPaths, config: &Config) -> Result<StatusReport> {
    let (manifest, state, plan) = dotfiles::plan_dotfiles(paths, config, &PlanOptions::default())?;
    let mut report = StatusReport {
        errors: manifest.errors.clone(),
        warnings: plan
            .warnings
            .iter()
            .chain(manifest.warnings.iter())
            .cloned()
            .collect(),
        ..StatusReport::default()
    };

    for action in &plan.actions {
        let status = match action.kind {
            ActionKind::Skip => "synced",
            ActionKind::Conflict => "conflict",
            _ => "drift",
        };
        let mut detail = action.reason.clone();
        let mut expected = expected_state(action);
        let mut actual = describe_target(&action.target);

        if action.mode == DotfileMode::Copy {
            let source_hash = state::content_hash(&action.source).ok();
            let target_hash = state::content_hash(&action.target).ok();
            expected = format!(
                "copy of {} ({})",
                action.source.display(),
                short_hash(source_hash.as_deref())
            );
            if target_hash.is_some() && !action.target.is_symlink() {
                actual = format!("file ({})", short_hash(target_hash.as_deref()));
            }

            if action.target.is_symlink() {
                detail = action.reason.clone();
            } else if source_hash.is_some() {
                if source_hash == target_hash {
                    detail = "source and target match".to_string();
                } else if let Some(live) = &target_hash {
                    if let Some(managed) = state.managed_for(&action.target) {
                        if managed.hash.as_ref() == Some(live) {
                            detail = "source changed since the last apply".to_string();
                        } else if managed.hash.as_ref() == source_hash.as_ref() {
                            detail = "target has local changes".to_string();
                        } else {
                            detail = "source and target both changed".to_string();
                        }
                    }
                }
            }
        }

        report.entries.push(StatusEntry {
            target: action.target.to_string_lossy().to_string(),
            source: action.source.to_string_lossy().to_string(),
            module: action.module.clone(),
            mode: action.mode.as_str().to_string(),
            status: status.to_string(),
            detail,
            expected,
            actual,
        });
    }

    let manifest_targets: HashSet<String> = manifest
        .entries
        .iter()
        .map(|entry| entry.target.to_string_lossy().to_string())
        .collect();
    for managed in &state.managed {
        if manifest_targets.contains(&managed.target) {
            continue;
        }
        report.orphans.push(StatusEntry {
            target: managed.target.clone(),
            source: managed.source.clone(),
            module: managed.module.clone(),
            mode: managed.mode.clone(),
            status: "drift".to_string(),
            detail: "managed target is no longer declared by any enabled module".to_string(),
            expected: format!("managed {} -> {}", managed.target, managed.source),
            actual: describe_target(Path::new(&managed.target)),
        });
    }

    report.backups = state
        .backups
        .iter()
        .map(|record| BackupRow {
            id: backup::backup_id(&paths.state_dir, record),
            target: record.target.clone(),
            path: record.path.clone(),
            module: record.module.clone(),
            created_at: record.created_at.clone(),
            legacy: record.legacy,
        })
        .collect();

    report.drift = !report.errors.is_empty()
        || report
            .entries
            .iter()
            .any(|entry| entry.status != "synced")
        || !report.orphans.is_empty();

    Ok(report)
}

fn expected_state(action: &crate::dotfiles::PlannedAction) -> String {
    match action.mode {
        DotfileMode::Copy => format!("copy of {}", action.source.display()),
        _ => format!("{} -> {}", action.target.display(), action.source.display()),
    }
}

fn short_hash(hash: Option<&str>) -> &str {
    match hash {
        Some(value) => value.get(..18).unwrap_or(value),
        None => "missing",
    }
}

fn describe_target(target: &Path) -> String {
    if target.is_symlink() {
        match fs::read_link(target) {
            Ok(destination) => format!("link -> {}", destination.display()),
            Err(_) => "symlink".to_string(),
        }
    } else if target.exists() {
        if target.is_dir() {
            "directory".to_string()
        } else {
            "file".to_string()
        }
    } else {
        "missing".to_string()
    }
}

fn print_status(report: &StatusReport, json: bool) -> Result<()> {
    if json {
        let output = serde_json::json!({
            "entries": report.entries.iter().map(status_entry_json).collect::<Vec<_>>(),
            "orphans": report.orphans.iter().map(status_entry_json).collect::<Vec<_>>(),
            "backups": report.backups.iter().map(|row| serde_json::json!({
                "id": &row.id,
                "target": &row.target,
                "path": &row.path,
                "module": &row.module,
                "created_at": &row.created_at,
                "legacy": row.legacy,
            })).collect::<Vec<_>>(),
            "errors": &report.errors,
            "warnings": &report.warnings,
            "drift": report.drift,
        });
        println!("{}", serde_json::to_string_pretty(&output)?);
        return Ok(());
    }

    if report.entries.is_empty() {
        println!("  {} No dotfiles configured", "ℹ".blue());
    }

    let synced = report.entries.iter().filter(|entry| entry.status == "synced").count();
    let drift = report.entries.iter().filter(|entry| entry.status == "drift").count();
    let conflicts = report
        .entries
        .iter()
        .filter(|entry| entry.status == "conflict")
        .count();

    println!(
        "  {} {} synced, {} drift, {} conflict{}",
        "⊙".blue(),
        synced,
        drift,
        conflicts,
        if conflicts == 1 { "" } else { "s" }
    );

    for entry in report.entries.iter().filter(|entry| entry.status != "synced") {
        let style = if entry.status == "conflict" {
            entry.status.as_str().red()
        } else {
            entry.status.as_str().yellow()
        };
        println!("  {} {}: {}", style, entry.target, entry.detail);
    }
    for entry in &report.orphans {
        println!("  {} {}: {}", "drift".yellow(), entry.target, entry.detail);
    }

    if !report.backups.is_empty() {
        println!(
            "  {} {} backup{} recorded; run 'dcli dotfiles restore --list'",
            "ℹ".blue(),
            report.backups.len(),
            if report.backups.len() == 1 { "" } else { "s" }
        );
    }
    for warning in &report.warnings {
        println!("  {} {}", "⚠".yellow(), warning);
    }
    for error in &report.errors {
        println!("  {} {}", "✗".red(), error);
    }

    Ok(())
}

fn status_entry_json(entry: &StatusEntry) -> serde_json::Value {
    serde_json::json!({
        "target": &entry.target,
        "source": &entry.source,
        "module": &entry.module,
        "mode": &entry.mode,
        "status": &entry.status,
        "detail": &entry.detail,
        "expected": &entry.expected,
        "actual": &entry.actual,
    })
}

fn print_diff(report: &StatusReport, json: bool) -> Result<()> {
    if json {
        let output = serde_json::json!({
            "entries": report.entries.iter().map(status_entry_json).collect::<Vec<_>>(),
            "orphans": report.orphans.iter().map(status_entry_json).collect::<Vec<_>>(),
            "errors": &report.errors,
            "warnings": &report.warnings,
            "drift": report.drift,
        });
        println!("{}", serde_json::to_string_pretty(&output)?);
        return Ok(());
    }

    for entry in &report.entries {
        println!("  [{}] {}", entry.status, entry.target);
        println!("      expected: {}", entry.expected);
        println!("      actual:   {}", entry.actual);
        if entry.status != "synced" {
            println!("      reason:   {}", entry.detail);
        }
    }
    for entry in &report.orphans {
        println!("  [drift] {}", entry.target);
        println!("      expected: {}", entry.expected);
        println!("      actual:   {}", entry.actual);
        println!("      reason:   {}", entry.detail);
    }
    for error in &report.errors {
        println!("  {} {}", "✗".red(), error);
    }

    Ok(())
}

fn print_apply_json(report: &ApplyReport, dry_run: bool) -> Result<()> {
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "dry_run": dry_run,
            "created": report.created,
            "updated": report.updated,
            "skipped": report.skipped,
            "backups": report.backups,
            "healed": report.healed,
            "conflicts": &report.conflicts,
            "errors": &report.errors,
            "warnings": &report.warnings,
        }))?
    );
    Ok(())
}
