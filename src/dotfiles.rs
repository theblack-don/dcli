use anyhow::{Context, Result};
use colored::*;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::config::{Config, ConfigPaths};

pub mod backup;
pub mod manifest;
pub mod plan;
pub mod state;

pub use manifest::{
    home_dir, load_manifest, DotfileMode, Manifest, ManifestPaths, OnConflict, ResolvedDotfile,
};
pub use plan::{ActionKind, ApplyReport, Plan, PlanOptions, PlannedAction};
pub use state::{BackupRecord, DotfilesState, ManagedDotfile, StateLock};

#[derive(Debug, Clone, Copy)]
pub struct ApplyOptions {
    pub force: bool,
    pub no_backup: bool,
    pub adopt_links: bool,
    pub dry_run: bool,
}

impl Default for ApplyOptions {
    fn default() -> Self {
        Self {
            force: false,
            no_backup: false,
            adopt_links: false,
            dry_run: false,
        }
    }
}

/// Collect the manifest, load state, and build a read-only plan.
pub fn plan_dotfiles(
    paths: &ConfigPaths,
    config: &Config,
    options: &PlanOptions,
) -> Result<(Manifest, DotfilesState, Plan)> {
    let manifest = load_manifest(paths, config)?;
    let state = state::load_state(paths)?;
    let home = manifest::canonical_home()?;
    let modules_dir = paths.modules_dir();
    let planned = plan::build_plan(&manifest, &state, &modules_dir, &home, options);
    Ok((manifest, state, planned))
}

/// Apply dotfiles through a locked, per-action state-saving executor.
pub fn apply_dotfiles(
    paths: &ConfigPaths,
    config: &Config,
    options: &ApplyOptions,
    json: bool,
) -> Result<ApplyReport> {
    let manifest = load_manifest(paths, config)?;

    if !manifest.is_valid() {
        let mut report = ApplyReport::default();
        report.errors = manifest.errors.clone();
        report.warnings = manifest.warnings.clone();
        if !json {
            for warning in &report.warnings {
                eprintln!("  {} {}", "⚠".yellow(), warning);
            }
            print_manifest_errors(&report.errors);
        }
        return Ok(report);
    }

    let home = manifest::canonical_home()?;
    let modules_dir = paths.modules_dir();

    let _lock = if options.dry_run {
        None
    } else {
        Some(StateLock::acquire(paths)?)
    };
    let mut state = state::load_state(paths)?;

    if !options.dry_run {
        let adopted = plan::adopt_matching_links(
            &manifest,
            &mut state,
            &modules_dir,
            options.adopt_links,
        );
        if adopted > 0 {
            state::save_state(paths, &state)?;
            if !json {
                println!(
                    "  {} adopted {} existing symlink{}",
                    "✓".green(),
                    adopted,
                    if adopted == 1 { "" } else { "s" }
                );
            }
        }
    }

    let plan_options = PlanOptions {
        force: options.force,
        no_backup: options.no_backup,
    };
    let planned = plan::build_plan(&manifest, &state, &modules_dir, &home, &plan_options);

    if options.dry_run {
        print_plan(&manifest, &planned, json);
        let mut report = ApplyReport::from_plan(&planned);
        report.warnings.extend(manifest.warnings);
        return Ok(report);
    }

    let mut report = plan::execute_plan(paths, &mut state, &planned, json)?;
    report.warnings.extend(manifest.warnings);
    // Persist migrations even when the plan contained only skips.
    state::save_state(paths, &state)?;

    if !json {
        print_apply_summary(&report);
    }

    Ok(report)
}

/// Sync entry point used by `dcli sync` and config restore.
pub fn sync_dotfiles(
    paths: &ConfigPaths,
    config: &Config,
    force: bool,
    json: bool,
) -> Result<()> {
    if !json {
        println!();
        println!("{}", "Syncing dotfiles...".blue());
    }

    let options = ApplyOptions {
        force,
        ..ApplyOptions::default()
    };
    let report = apply_dotfiles(paths, config, &options, json)?;

    if !report.errors.is_empty() {
        anyhow::bail!(
            "Dotfile manifest has {} error(s); nothing was changed",
            report.errors.len()
        );
    }
    if !report.conflicts.is_empty() {
        anyhow::bail!(
            "{} dotfile conflict(s) need attention; run 'dcli dotfiles status'",
            report.conflicts.len()
        );
    }

    Ok(())
}

/// Print the plan without applying it (used by `sync --dry-run`).
pub fn print_dotfiles_plan(
    paths: &ConfigPaths,
    config: &Config,
    force: bool,
    json: bool,
) -> Result<()> {
    let options = PlanOptions {
        force,
        no_backup: false,
    };
    let (manifest, _state, planned) = plan_dotfiles(paths, config, &options)?;
    if !manifest.is_valid() {
        if json {
            print_plan(&manifest, &planned, true);
        } else {
            print_manifest_errors(&manifest.errors);
        }
        anyhow::bail!(
            "Dotfile manifest has {} error(s); nothing was changed",
            manifest.errors.len()
        );
    }
    print_plan(&manifest, &planned, json);
    Ok(())
}

fn print_manifest_errors(errors: &[String]) {
    eprintln!("{}", "Dotfile configuration errors:".red().bold());
    for error in errors {
        eprintln!("  {} {}", "✗".red(), error);
    }
}

fn print_plan(manifest: &Manifest, plan: &Plan, json: bool) {
    if json {
        let actions: Vec<serde_json::Value> = plan
            .actions
            .iter()
            .map(|action| {
                serde_json::json!({
                    "action": action.kind.as_str(),
                    "target": action.target.to_string_lossy(),
                    "source": action.source.to_string_lossy(),
                    "module": &action.module,
                    "mode": action.mode.as_str(),
                    "reason": &action.reason,
                    "manual": &action.manual,
                })
            })
            .collect();
        let warnings: Vec<String> = plan
            .warnings
            .iter()
            .chain(manifest.warnings.iter())
            .cloned()
            .collect();
        let output = serde_json::json!({
            "actions": actions,
            "warnings": warnings,
            "errors": &manifest.errors,
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&output).unwrap_or_else(|_| "{}".to_string())
        );
        return;
    }

    for action in plan
        .actions
        .iter()
        .filter(|action| action.kind != ActionKind::Skip)
    {
        println!("  {} {}", plan_symbol(action.kind), action.target.display());
        println!("      {} {}", "→".dimmed(), action.source.display());
        println!("      {}", action.reason.as_str().dimmed());
        if let Some(manual) = &action.manual {
            println!("      {} {}", "manual:".yellow(), manual);
        }
    }

    if plan.actions.is_empty() {
        println!("  {} No dotfiles configured", "ℹ".blue());
        return;
    }

    let changes = plan
        .actions
        .iter()
        .filter(|action| action.kind.is_change())
        .count();
    let conflicts = plan.conflicts().len();
    println!();
    println!(
        "  {} {} change(s), {} conflict(s)",
        "⊙".blue(),
        changes,
        conflicts
    );
    for warning in plan.warnings.iter().chain(manifest.warnings.iter()) {
        println!("  {} {}", "⚠".yellow(), warning);
    }
}

fn plan_symbol(kind: ActionKind) -> colored::ColoredString {
    match kind {
        ActionKind::Create => "create".green(),
        ActionKind::ReplaceLink => "replace".yellow(),
        ActionKind::Skip => "in sync".dimmed(),
        ActionKind::BackupThenLink => "backup + link".yellow(),
        ActionKind::HealParent => "heal parent".yellow(),
        ActionKind::Conflict => "conflict".red(),
    }
}

fn print_apply_summary(report: &ApplyReport) {
    if report.created > 0 {
        println!(
            "  {} {} symlink{} created",
            "✓".green(),
            report.created,
            if report.created == 1 { "" } else { "s" }
        );
    }
    if report.updated > 0 {
        println!(
            "  {} {} symlink{} updated",
            "✓".green(),
            report.updated,
            if report.updated == 1 { "" } else { "s" }
        );
    }
    if report.backups > 0 {
        println!(
            "  {} {} backup{} created",
            "✓".green(),
            report.backups,
            if report.backups == 1 { "" } else { "s" }
        );
    }
    if report.healed > 0 {
        println!("  {} {} parent repaired", "✓".green(), report.healed);
    }
    if report.skipped > 0 {
        println!(
            "  {} {} dotfile{} already in sync",
            "✓".dimmed(),
            report.skipped,
            if report.skipped == 1 { "" } else { "s" }
        );
    }
    if !report.conflicts.is_empty() {
        println!(
            "  {} {} conflict{} need attention",
            "!".yellow(),
            report.conflicts.len(),
            if report.conflicts.len() == 1 { "" } else { "s" }
        );
    }
    for warning in &report.warnings {
        println!("  {} {}", "⚠".yellow(), warning);
    }
}

/// Remove owned links for modules that are no longer enabled.
pub fn prune_dotfiles(paths: &ConfigPaths, config: &Config, json: bool) -> Result<()> {
    let _lock = StateLock::acquire(paths)?;
    let mut state = state::load_state(paths)?;
    let enabled: HashSet<&str> = config.enabled_modules.iter().map(|name| name.as_str()).collect();
    let modules_dir = paths.modules_dir();
    let modules_dir = fs::canonicalize(&modules_dir).unwrap_or(modules_dir);

    let mut removed = Vec::new();
    let mut kept = Vec::new();
    let managed = state.managed.clone();
    for entry in managed {
        if enabled.contains(entry.module.as_str()) {
            kept.push(entry);
            continue;
        }

        let target = PathBuf::from(&entry.target);
        if plan::remove_owned_target(&target, &entry, &modules_dir)? {
            if !json {
                println!(
                    "  {} Removed symlink: {}",
                    "✗".yellow(),
                    target.display()
                );
            }
            removed.push(entry.target.clone());
        } else {
            if !json {
                println!(
                    "  {} Leaving {}: it is no longer a dotfile-owned link",
                    "!".yellow(),
                    target.display()
                );
            }
            kept.push(entry);
        }
    }

    state.managed = kept;
    state::save_state(paths, &state)?;

    let retained_backups = state.backups.len();
    if !json && !removed.is_empty() {
        println!(
            "  {} {} dotfile symlink{} pruned",
            "✓".green(),
            removed.len(),
            if removed.len() == 1 { "" } else { "s" }
        );
    }
    if !json && retained_backups > 0 {
        println!(
            "  {} {} backup{} retained; use 'dcli dotfiles restore --list' to restore",
            "ℹ".blue(),
            retained_backups,
            if retained_backups == 1 { "" } else { "s" }
        );
    }

    Ok(())
}

#[derive(Debug)]
pub struct AdoptOutcome {
    pub target: PathBuf,
    pub source: PathBuf,
    pub mode: DotfileMode,
    pub hash: Option<String>,
}

/// Adopt a live target into dcli management. For copy mode the live content
/// becomes the source of truth.
pub fn adopt_dotfile(paths: &ConfigPaths, config: &Config, raw_target: &str) -> Result<AdoptOutcome> {
    let manifest = load_manifest(paths, config)?;
    if !manifest.is_valid() {
        print_manifest_errors(&manifest.errors);
        anyhow::bail!("Dotfile manifest has {} error(s)", manifest.errors.len());
    }

    let home = manifest::canonical_home()?;
    let target = normalize_cli_path(raw_target, &home)?;
    let entry = manifest
        .entries
        .iter()
        .find(|entry| entry.target == target)
        .with_context(|| {
            format!(
                "No dotfile entry targets {}; add it to a module first",
                target.display()
            )
        })?;

    let _lock = StateLock::acquire(paths)?;
    let mut state = state::load_state(paths)?;
    let modules_dir = paths.modules_dir();
    let modules_dir = fs::canonicalize(&modules_dir).unwrap_or(modules_dir);

    let is_owned_link = fs::symlink_metadata(&entry.target)
        .map(|meta| meta.file_type().is_symlink())
        .unwrap_or(false)
        && manifest::symlink_destination_real(&entry.target)
            .as_deref()
            .map(|destination| manifest::is_within(destination, &modules_dir))
            .unwrap_or(false);
    if is_owned_link {
        state.upsert_managed(ManagedDotfile {
            target: entry.target.to_string_lossy().to_string(),
            source: entry.source.to_string_lossy().to_string(),
            mode: entry.mode.as_str().to_string(),
            module: entry.module.clone(),
            linked_at: chrono::Utc::now().to_rfc3339(),
            hash: None,
        });
        state::save_state(paths, &state)?;
        return Ok(AdoptOutcome {
            target: entry.target.clone(),
            source: entry.source.clone(),
            mode: entry.mode,
            hash: None,
        });
    }

    if entry.mode != DotfileMode::Copy {
        anyhow::bail!(
            "{} is not a copy-mode entry; use 'dcli dotfiles apply --adopt-links' for existing symlinks or set mode: copy",
            entry.target.display()
        );
    }

    let live_meta = fs::metadata(&entry.target)
        .with_context(|| format!("Target does not exist: {}", entry.target.display()))?;
    if !live_meta.is_file() {
        anyhow::bail!(
            "Copy-mode adoption requires a regular file target: {}",
            entry.target.display()
        );
    }

    copy_file_atomic(&entry.target, &entry.source)?;
    let hash = state::content_hash(&entry.source)?;
    state.upsert_managed(ManagedDotfile {
        target: entry.target.to_string_lossy().to_string(),
        source: entry.source.to_string_lossy().to_string(),
        mode: entry.mode.as_str().to_string(),
        module: entry.module.clone(),
        linked_at: chrono::Utc::now().to_rfc3339(),
        hash: Some(hash.clone()),
    });
    state::save_state(paths, &state)?;

    Ok(AdoptOutcome {
        target: entry.target.clone(),
        source: entry.source.clone(),
        mode: entry.mode,
        hash: Some(hash),
    })
}

fn copy_file_atomic(source: &Path, target: &Path) -> Result<()> {
    let parent = target
        .parent()
        .with_context(|| format!("Target has no parent: {}", target.display()))?;
    fs::create_dir_all(parent)
        .with_context(|| format!("Failed to create directory: {}", parent.display()))?;
    let temp = parent.join(format!(
        ".dcli-tmp.{}",
        std::process::id()
    ));
    fs::copy(source, &temp).with_context(|| {
        format!(
            "Failed to copy {} to {}",
            source.display(),
            temp.display()
        )
    })?;
    fs::rename(&temp, target).with_context(|| {
        format!(
            "Failed to replace {} from {}",
            target.display(),
            source.display()
        )
    })
}

fn normalize_cli_path(raw: &str, home: &Path) -> Result<PathBuf> {
    let expanded = manifest::expand_tilde(raw, home)?;
    let absolute = if expanded.is_absolute() {
        expanded
    } else {
        std::env::current_dir()?.join(expanded)
    };
    Ok(manifest::resolve_ancestors(
        &manifest::normalize_lexical(&absolute),
    ))
}

#[derive(Debug, Default)]
pub struct UnlinkReport {
    pub removed: Vec<String>,
    pub skipped: Vec<String>,
    pub restored: Vec<String>,
}

pub fn unlink_dotfiles(
    paths: &ConfigPaths,
    targets: &[String],
    restore_backup: bool,
) -> Result<UnlinkReport> {
    let _lock = StateLock::acquire(paths)?;
    let mut state = state::load_state(paths)?;
    let home = manifest::canonical_home()?;
    let modules_dir = paths.modules_dir();
    let modules_dir = fs::canonicalize(&modules_dir).unwrap_or(modules_dir);

    let selected: Option<HashSet<PathBuf>> = if targets.is_empty() {
        None
    } else {
        let mut set = HashSet::new();
        for target in targets {
            set.insert(normalize_cli_path(target, &home)?);
        }
        Some(set)
    };

    let mut report = UnlinkReport::default();
    for managed in state.managed.clone() {
        let target = PathBuf::from(&managed.target);
        if let Some(selected) = &selected {
            if !selected.contains(&target) {
                continue;
            }
        }

        if !plan::remove_owned_target(&target, &managed, &modules_dir)? {
            report.skipped.push(managed.target.clone());
            continue;
        }

        let _ = state.remove_managed(&target);
        state::save_state(paths, &state)?;
        report.removed.push(managed.target.clone());

        if restore_backup {
            if let Some(record) = latest_backup(&state, &managed.target) {
                if backup::path_exists(&target) {
                    backup::remove_path(&target)?;
                }
                backup::restore_record(&paths.state_dir, &record)?;
                state.remove_backup(&record.target, &record.path);
                state::save_state(paths, &state)?;
                report.restored.push(record.target.clone());
            }
        }
    }

    Ok(report)
}

fn latest_backup(state: &DotfilesState, target: &str) -> Option<BackupRecord> {
    state
        .backups
        .iter()
        .rev()
        .find(|record| record.target == target)
        .cloned()
}

pub fn list_backups(paths: &ConfigPaths) -> Result<Vec<(String, BackupRecord)>> {
    let state = state::load_state(paths)?;
    Ok(state
        .backups
        .into_iter()
        .map(|record| (backup::backup_id(&paths.state_dir, &record), record))
        .collect())
}

#[derive(Debug, Default)]
pub struct RestoreReport {
    pub restored: Vec<String>,
}

pub fn restore_backup(paths: &ConfigPaths, id: &str, force: bool) -> Result<RestoreReport> {
    let _lock = StateLock::acquire(paths)?;
    let mut state = state::load_state(paths)?;
    let modules_dir = paths.modules_dir();
    let modules_dir = fs::canonicalize(&modules_dir).unwrap_or(modules_dir);
    let home = manifest::canonical_home()?;

    let normalized = normalize_cli_path(id, &home).ok();
    let by_id: Vec<BackupRecord> = state
        .backups
        .iter()
        .filter(|record| backup::backup_id(&paths.state_dir, record) == id)
        .cloned()
        .collect();
    let mut matches: Vec<BackupRecord> = if by_id.is_empty() {
        state
            .backups
            .iter()
            .filter(|record| {
                record.target == id
                    || record.path == id
                    || normalized
                        .as_ref()
                        .map(|path| path.as_path() == Path::new(&record.target))
                        .unwrap_or(false)
            })
            .cloned()
            .collect()
    } else {
        by_id
    };

    if matches.is_empty() {
        anyhow::bail!("No dotfile backup matches '{}'", id);
    }
    if matches.len() > 1 {
        if id == "legacy" {
            anyhow::bail!(
                "'legacy' matches {} sibling backups; pass a target path instead",
                matches.len()
            );
        }
        anyhow::bail!(
            "'{}' matches {} backups; pass a backup id from 'dcli dotfiles restore --list'",
            id,
            matches.len()
        );
    }
    matches.sort_by(|a, b| a.created_at.cmp(&b.created_at));

    let mut report = RestoreReport::default();
    for record in matches {
        let target = PathBuf::from(&record.target);
        if backup::path_exists(&target) {
            let managed = state.managed_for(&target);
            if !force && !plan::target_matches_managed(&target, managed, &modules_dir) {
                anyhow::bail!(
                    "{} changed since it was backed up; re-run with --force to replace it",
                    target.display()
                );
            }
            backup::remove_path(&target)?;
        }

        backup::restore_record(&paths.state_dir, &record)?;
        let _ = state.remove_managed(&target);
        state.remove_backup(&record.target, &record.path);
        state::save_state(paths, &state)?;
        report.restored.push(record.target.clone());
    }

    Ok(report)
}

#[derive(Debug, Default)]
pub struct DoctorReport {
    pub issues: Vec<String>,
    pub warnings: Vec<String>,
    pub fixed: Vec<String>,
    pub imported: usize,
}

pub fn doctor_dotfiles(
    paths: &ConfigPaths,
    config: &Config,
    fix: bool,
    import_legacy_backups: bool,
) -> Result<DoctorReport> {
    let _lock = if fix || import_legacy_backups {
        Some(StateLock::acquire(paths)?)
    } else {
        None
    };
    let mut state = state::load_state(paths)?;
    let mut report = DoctorReport::default();

    let manifest = load_manifest(paths, config)?;
    for error in &manifest.errors {
        report.issues.push(format!("manifest: {}", error));
    }
    for warning in &manifest.warnings {
        report.warnings.push(warning.clone());
    }

    if state.version < state::STATE_VERSION {
        report
            .issues
            .push(format!("state version {} will be migrated", state.version));
    }

    for managed in state.managed.clone() {
        let target = PathBuf::from(&managed.target);
        let source = PathBuf::from(&managed.source);
        let issue = match fs::symlink_metadata(&target) {
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                Some(format!("{} is missing", target.display()))
            }
            Err(err) => Some(format!("cannot inspect {}: {}", target.display(), err)),
            Ok(meta) if meta.file_type().is_symlink() => {
                let matches = fs::canonicalize(&target)
                    .ok()
                    .as_deref()
                    .map(|real| real == source.as_path())
                    .unwrap_or(false);
                if matches {
                    None
                } else {
                    Some(format!(
                        "{} points somewhere other than {}",
                        target.display(),
                        source.display()
                    ))
                }
            }
            Ok(meta) if meta.is_dir() => Some(format!(
                "{} is a real directory, not a managed link",
                target.display()
            )),
            Ok(_) => {
                if managed.mode == "copy" {
                    let live = state::content_hash(&target).ok();
                    if managed.hash.as_ref() == live.as_ref() {
                        None
                    } else {
                        Some(format!("{} has local changes", target.display()))
                    }
                } else {
                    Some(format!("{} is a real file, not a managed link", target.display()))
                }
            }
        };

        let Some(issue) = issue else {
            continue;
        };
        report.issues.push(issue.clone());

        if !fix {
            continue;
        }

        if !source.exists() {
            report
                .issues
                .push(format!("cannot repair {}: source {} is missing", target.display(), source.display()));
            continue;
        }

        let blocked = fs::symlink_metadata(&target)
            .map(|meta| !meta.file_type().is_symlink())
            .unwrap_or(false);
        if blocked {
            report.issues.push(format!(
                "cannot repair {} automatically: move the existing path aside first",
                target.display()
            ));
            continue;
        }

        let repair = match managed.mode.as_str() {
            "copy" => plan::write_copy_atomic(&source, &target),
            _ => plan::atomic_symlink(&source, &target),
        };
        if let Err(err) = repair {
            report.issues.push(format!(
                "cannot repair {}: {:#}",
                target.display(),
                err
            ));
            continue;
        }
        if let Some(entry) = state.managed.iter_mut().find(|entry| entry.target == managed.target) {
            entry.linked_at = chrono::Utc::now().to_rfc3339();
            if managed.mode == "copy" {
                entry.hash = Some(state::content_hash(&source)?);
            }
        }
        state::save_state(paths, &state)?;
        report.issues.retain(|item| item != &issue);
        report.fixed.push(issue);
    }

    for record in state.backups.clone() {
        if !backup::path_exists(Path::new(&record.path)) {
            let issue = format!("backup payload missing: {}", record.path);
            report.issues.push(issue.clone());
            if fix {
                state.remove_backup(&record.target, &record.path);
                state::save_state(paths, &state)?;
                report.issues.retain(|item| item != &issue);
                report.fixed.push(format!("dropped stale backup record {}", record.path));
            }
        }
    }

    if import_legacy_backups {
        report.imported = import_legacy_records(&mut state)?;
        if report.imported > 0 {
            state::save_state(paths, &state)?;
        }
    }

    // Always persist migrations and state repairs when --fix was requested.
    if fix {
        state::save_state(paths, &state)?;
    }

    Ok(report)
}

fn import_legacy_records(state: &mut DotfilesState) -> Result<usize> {
    let mut imported = 0;

    for legacy in state.backed_up.clone() {
        let stored = PathBuf::from(&legacy.backup);
        if !backup::path_exists(&stored) {
            continue;
        }
        let exists = state
            .backups
            .iter()
            .any(|record| record.target == legacy.target && record.path == legacy.backup);
        if exists {
            continue;
        }
        let record =
            backup::import_legacy_backup(Path::new(&legacy.target), &stored, &legacy.module, "v1-import")?;
        state.record_backup(record);
        imported += 1;
    }

    let targets: HashSet<String> = state
        .backed_up
        .iter()
        .map(|legacy| legacy.target.clone())
        .chain(state.managed.iter().map(|managed| managed.target.clone()))
        .collect();
    for target in targets {
        let path = PathBuf::from(&target);
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            continue;
        };
        let prefix = format!("{}.backup.", name.to_string_lossy());
        let Ok(read_dir) = fs::read_dir(parent) else {
            continue;
        };
        for entry in read_dir.filter_map(|entry| entry.ok()) {
            let file_name = entry.file_name().to_string_lossy().to_string();
            if !file_name.starts_with(prefix.as_str()) {
                continue;
            }
            let stored = entry.path();
            let exists = state
                .backups
                .iter()
                .any(|record| record.target == target && Path::new(&record.path) == stored.as_path());
            if exists {
                continue;
            }
            let module = state
                .managed
                .iter()
                .find(|managed| managed.target == target)
                .map(|managed| managed.module.clone())
                .unwrap_or_default();
            let record = backup::import_legacy_backup(&path, &stored, &module, "sibling-scan")?;
            state.record_backup(record);
            imported += 1;
        }
    }

    Ok(imported)
}
