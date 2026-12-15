use anyhow::{Context, Result};
use colored::*;
use std::fs;
use std::os::unix::fs as unix_fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use walkdir::WalkDir;

use super::backup;
use super::manifest::{
    is_within, normalize_lexical, symlink_destination, symlink_destination_real, DotfileMode,
    Manifest, OnConflict, ResolvedDotfile,
};
use super::state::{self, DotfilesState, ManagedDotfile};
use crate::config::ConfigPaths;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionKind {
    Create,
    ReplaceLink,
    Skip,
    BackupThenLink,
    HealParent,
    Conflict,
}

impl ActionKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::ReplaceLink => "replace-link",
            Self::Skip => "skip",
            Self::BackupThenLink => "backup-then-link",
            Self::HealParent => "heal-parent",
            Self::Conflict => "conflict",
        }
    }

    pub fn is_change(&self) -> bool {
        matches!(
            self,
            Self::Create | Self::ReplaceLink | Self::BackupThenLink | Self::HealParent
        )
    }
}

#[derive(Debug, Clone)]
pub struct PlannedAction {
    pub kind: ActionKind,
    pub target: PathBuf,
    pub source: PathBuf,
    pub module: String,
    pub mode: DotfileMode,
    pub reason: String,
    pub manual: Option<String>,
    /// Symlinks that must be removed to restore a real parent directory.
    pub heal_parents: Vec<PathBuf>,
    /// Tree directories are created as real directories, not links.
    pub is_dir: bool,
}

#[derive(Debug, Default)]
pub struct Plan {
    pub actions: Vec<PlannedAction>,
    pub warnings: Vec<String>,
}

impl Plan {
    pub fn has_changes(&self) -> bool {
        self.actions.iter().any(|action| action.kind.is_change())
    }

    pub fn conflicts(&self) -> Vec<&PlannedAction> {
        self.actions
            .iter()
            .filter(|action| action.kind == ActionKind::Conflict)
            .collect()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PlanOptions {
    pub force: bool,
    /// Refuse to move real paths aside instead of backing them up.
    pub no_backup: bool,
}

impl Default for PlanOptions {
    fn default() -> Self {
        Self {
            force: false,
            no_backup: false,
        }
    }
}

/// Build a plan without touching the filesystem.
pub fn build_plan(
    manifest: &Manifest,
    state: &DotfilesState,
    modules_dir: &Path,
    home: &Path,
    options: &PlanOptions,
) -> Plan {
    let modules_dir = fs::canonicalize(modules_dir)
        .unwrap_or_else(|_| normalize_lexical(modules_dir));
    let planner = Planner {
        state,
        home,
        modules_dir: &modules_dir,
        options,
    };
    let mut plan = Plan::default();

    for entry in &manifest.entries {
        if entry.mode == DotfileMode::Tree {
            planner.plan_tree(entry, &mut plan);
        } else {
            let action = planner.classify(
                entry,
                &entry.source,
                &entry.target,
                entry.mode,
                false,
            );
            plan.actions.push(action);
        }
    }

    plan
}

struct Planner<'a> {
    state: &'a DotfilesState,
    home: &'a Path,
    modules_dir: &'a Path,
    options: &'a PlanOptions,
}

impl<'a> Planner<'a> {
    fn plan_tree(&self, entry: &ResolvedDotfile, plan: &mut Plan) {
        let root_action = self.classify_tree_dir(entry, &entry.source, &entry.target);
        let root_blocked = root_action.kind == ActionKind::Conflict;
        plan.actions.push(root_action);
        if root_blocked {
            return;
        }

        let patterns = compile_ignore(&entry.ignore, &mut plan.warnings);
        let source_root = entry.source.clone();
        let walker = WalkDir::new(&source_root)
            .follow_links(false)
            .into_iter()
            .filter_entry(|item| {
                if item.path() == source_root.as_path() {
                    return true;
                }
                match item.path().strip_prefix(&source_root) {
                    Ok(relative) => !is_ignored(relative, &patterns),
                    Err(_) => true,
                }
            });

        let mut items = Vec::new();
        for item in walker.filter_map(|item| item.ok()) {
            if item.path() == entry.source.as_path() {
                continue;
            }
            let Ok(relative) = item.path().strip_prefix(&entry.source) else {
                continue;
            };
            items.push((
                relative.components().count(),
                relative.to_path_buf(),
                item.file_type().is_dir(),
            ));
        }
        items.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

        let mut blocked_dirs: Vec<PathBuf> = Vec::new();
        for (_, relative, is_dir) in items {
            let target = entry.target.join(&relative);
            if blocked_dirs.iter().any(|blocked| target.starts_with(blocked)) {
                continue;
            }
            let source = entry.source.join(&relative);
            if is_dir {
                let action = self.classify_tree_dir(entry, &source, &target);
                if action.kind == ActionKind::Conflict {
                    blocked_dirs.push(target);
                }
                plan.actions.push(action);
            } else {
                plan.actions.push(self.classify(
                    entry,
                    &source,
                    &target,
                    DotfileMode::Tree,
                    false,
                ));
            }
        }
    }

    fn classify_tree_dir(
        &self,
        entry: &ResolvedDotfile,
        source: &Path,
        target: &Path,
    ) -> PlannedAction {
        if let Some(action) = self.parent_action(entry, source, target, DotfileMode::Tree, true) {
            return action;
        }

        match fs::symlink_metadata(target) {
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => self.action(
                entry,
                ActionKind::Create,
                target,
                source,
                DotfileMode::Tree,
                "directory is missing",
                None,
                true,
                Vec::new(),
            ),
            Err(err) => self.action(
                entry,
                ActionKind::Conflict,
                target,
                source,
                DotfileMode::Tree,
                format!("cannot inspect target: {}", err),
                None,
                true,
                Vec::new(),
            ),
            Ok(meta) if meta.file_type().is_symlink() => {
                let destination = symlink_destination_real(target);
                let owned = destination
                    .as_deref()
                    .map(|path| is_within(path, self.modules_dir))
                    .unwrap_or(false);
                let matches_source = fs::canonicalize(target)
                    .ok()
                    .as_deref()
                    .map(|real| real == source)
                    .unwrap_or(false);
                if owned || matches_source || self.options.force {
                    self.action(
                        entry,
                        ActionKind::ReplaceLink,
                        target,
                        source,
                        DotfileMode::Tree,
                        "replacing a dotfile-owned symlink with a real directory",
                        None,
                        true,
                        Vec::new(),
                    )
                } else {
                    self.action(
                        entry,
                        ActionKind::Conflict,
                        target,
                        source,
                        DotfileMode::Tree,
                        "tree directory is occupied by a foreign symlink",
                        Some(manual_link_command(target, source)),
                        true,
                        Vec::new(),
                    )
                }
            }
            Ok(meta) if meta.is_dir() => self.action(
                entry,
                ActionKind::Skip,
                target,
                source,
                DotfileMode::Tree,
                "directory already exists",
                None,
                true,
                Vec::new(),
            ),
            Ok(_) => self.real_path_action(entry, target, source, DotfileMode::Tree, true),
        }
    }

    fn classify(
        &self,
        entry: &ResolvedDotfile,
        source: &Path,
        target: &Path,
        mode: DotfileMode,
        is_dir: bool,
    ) -> PlannedAction {
        if mode == DotfileMode::Copy && !source.exists() {
            let target_exists = target.exists() || target.is_symlink();
            let reason = if target_exists {
                "copy source is missing; adopt the live target first"
            } else {
                "copy source is missing and the target does not exist; create one of them"
            };
            return self.action(
                entry,
                ActionKind::Conflict,
                target,
                source,
                mode,
                reason,
                if target_exists {
                    Some(format!("dcli dotfiles adopt '{}'", target.display()))
                } else {
                    None
                },
                is_dir,
                Vec::new(),
            );
        }

        if let Some(action) = self.parent_action(entry, source, target, mode, is_dir) {
            return action;
        }

        match fs::symlink_metadata(target) {
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => self.action(
                entry,
                ActionKind::Create,
                target,
                source,
                mode,
                "target is missing",
                None,
                is_dir,
                Vec::new(),
            ),
            Err(err) => self.action(
                entry,
                ActionKind::Conflict,
                target,
                source,
                mode,
                format!("cannot inspect target: {}", err),
                None,
                is_dir,
                Vec::new(),
            ),
            Ok(meta) if meta.file_type().is_symlink() => {
                if mode == DotfileMode::Copy {
                    if fs::canonicalize(target).ok().as_deref() == Some(source) {
                        return self.action(
                            entry,
                            ActionKind::ReplaceLink,
                            target,
                            source,
                            mode,
                            "converting a link to a managed copy",
                            None,
                            is_dir,
                            Vec::new(),
                        );
                    }
                    let destination = symlink_destination_real(target);
                    let owned = destination
                        .as_deref()
                        .map(|path| is_within(path, self.modules_dir))
                        .unwrap_or(false);
                    if owned || self.options.force {
                        return self.action(
                            entry,
                            ActionKind::ReplaceLink,
                            target,
                            source,
                            mode,
                            "replacing a symlink with a managed copy",
                            None,
                            is_dir,
                            Vec::new(),
                        );
                    }
                    return self.action(
                        entry,
                        ActionKind::Conflict,
                        target,
                        source,
                        mode,
                        "copy target is a foreign symlink",
                        Some(format!(
                            "rm -- '{}' && dcli dotfiles apply",
                            target.display()
                        )),
                        is_dir,
                        Vec::new(),
                    );
                }

                if fs::canonicalize(target).ok().as_deref() == Some(source) {
                    return self.action(
                        entry,
                        ActionKind::Skip,
                        target,
                        source,
                        mode,
                        "already linked to the configured source",
                        None,
                        is_dir,
                        Vec::new(),
                    );
                }

                let destination = symlink_destination_real(target);
                let owned = destination
                    .as_deref()
                    .map(|path| is_within(path, self.modules_dir))
                    .unwrap_or(false);
                if owned {
                    self.action(
                        entry,
                        ActionKind::ReplaceLink,
                        target,
                        source,
                        mode,
                        "replacing a stale dotfile-owned symlink",
                        None,
                        is_dir,
                        Vec::new(),
                    )
                } else if self.options.force {
                    self.action(
                        entry,
                        ActionKind::ReplaceLink,
                        target,
                        source,
                        mode,
                        "replacing a foreign symlink because --force was requested",
                        None,
                        is_dir,
                        Vec::new(),
                    )
                } else {
                    self.action(
                        entry,
                        ActionKind::Conflict,
                        target,
                        source,
                        mode,
                        "target is a foreign symlink",
                        Some(manual_link_command(target, source)),
                        is_dir,
                        Vec::new(),
                    )
                }
            }
            Ok(_) => self.real_path_action(entry, target, source, mode, is_dir),
        }
    }

    fn real_path_action(
        &self,
        entry: &ResolvedDotfile,
        target: &Path,
        source: &Path,
        mode: DotfileMode,
        is_dir: bool,
    ) -> PlannedAction {
        if mode == DotfileMode::Copy {
            if let Some(managed) = self.state.managed_for(target) {
                if managed.mode == "copy" {
                    let live_hash = state::content_hash(target).ok();
                    let source_hash = state::content_hash(source).ok();
                    match (&managed.hash, &live_hash) {
                        (Some(recorded), Some(live)) if recorded == live => {
                            if source_hash.as_ref() == Some(live) {
                                return self.action(
                                    entry,
                                    ActionKind::Skip,
                                    target,
                                    source,
                                    mode,
                                    "copy is up to date",
                                    None,
                                    is_dir,
                                    Vec::new(),
                                );
                            }
                            return self.action(
                                entry,
                                ActionKind::Create,
                                target,
                                source,
                                mode,
                                "source changed since the last apply",
                                None,
                                is_dir,
                                Vec::new(),
                            );
                        }
                        _ => {
                            if self.options.force {
                                return self.backup_or_conflict(
                                    entry,
                                    target,
                                    source,
                                    mode,
                                    is_dir,
                                    "local changes detected; replacing because --force was requested",
                                );
                            }
                            return self.action(
                                entry,
                                ActionKind::Conflict,
                                target,
                                source,
                                mode,
                                "copy target has local changes since the last apply",
                                Some(format!(
                                    "mv -- '{}' '{}.local-changes' && dcli dotfiles apply",
                                    target.display(),
                                    target.display()
                                )),
                                is_dir,
                                Vec::new(),
                            );
                        }
                    }
                }
            }
        }

        self.backup_or_conflict(
            entry,
            target,
            source,
            mode,
            is_dir,
            "a real file or directory already exists",
        )
    }

    fn backup_or_conflict(
        &self,
        entry: &ResolvedDotfile,
        target: &Path,
        source: &Path,
        mode: DotfileMode,
        is_dir: bool,
        reason: &str,
    ) -> PlannedAction {
        if self.options.no_backup {
            return self.action(
                entry,
                ActionKind::Conflict,
                target,
                source,
                mode,
                format!("{}; refusing to replace it without a backup", reason),
                Some(format!(
                    "mv -- '{}' '{}.pre-dcli' && dcli dotfiles apply",
                    target.display(),
                    target.display()
                )),
                is_dir,
                Vec::new(),
            );
        }

        if entry.on_conflict == OnConflict::Abort {
            return self.action(
                entry,
                ActionKind::Conflict,
                target,
                source,
                mode,
                format!("{} and on_conflict=abort", reason),
                Some(format!(
                    "mv -- '{}' '{}.backup.$(date +%Y%m%d_%H%M%S)'",
                    target.display(),
                    target.display()
                )),
                is_dir,
                Vec::new(),
            );
        }

        self.action(
            entry,
            ActionKind::BackupThenLink,
            target,
            source,
            mode,
            reason,
            None,
            is_dir,
            Vec::new(),
        )
    }

    /// Detect a parent that cannot be traversed, repairing only dotfile-owned
    /// links under the config modules directory.
    fn parent_action(
        &self,
        entry: &ResolvedDotfile,
        source: &Path,
        target: &Path,
        mode: DotfileMode,
        is_dir: bool,
    ) -> Option<PlannedAction> {
        let blocker = find_parent_blocker(target, self.home, self.modules_dir)?;
        match blocker.healable {
            true => Some(self.action(
                entry,
                ActionKind::HealParent,
                target,
                source,
                mode,
                format!(
                    "removing dotfile-owned symlink blocking parent {}",
                    blocker.path.display()
                ),
                None,
                is_dir,
                vec![blocker.path],
            )),
            false => Some(self.action(
                entry,
                ActionKind::Conflict,
                target,
                source,
                mode,
                blocker.reason,
                Some(format!(
                    "mv -- '{}' '{}.dcli-conflict' && mkdir -p -- '{}'",
                    blocker.path.display(),
                    blocker.path.display(),
                    target.parent().unwrap_or(Path::new(".")).display()
                )),
                is_dir,
                Vec::new(),
            )),
        }
    }

    fn action(
        &self,
        entry: &ResolvedDotfile,
        kind: ActionKind,
        target: &Path,
        source: &Path,
        mode: DotfileMode,
        reason: impl Into<String>,
        manual: Option<String>,
        is_dir: bool,
        heal_parents: Vec<PathBuf>,
    ) -> PlannedAction {
        PlannedAction {
            kind,
            target: target.to_path_buf(),
            source: source.to_path_buf(),
            module: entry.module.clone(),
            mode,
            reason: reason.into(),
            manual,
            heal_parents,
            is_dir,
        }
    }
}

struct ParentBlocker {
    path: PathBuf,
    healable: bool,
    reason: String,
}

fn find_parent_blocker(target: &Path, home: &Path, modules_dir: &Path) -> Option<ParentBlocker> {
    let relative = target.strip_prefix(home).ok()?;
    let components: Vec<_> = relative.components().collect();
    let mut current = home.to_path_buf();

    for (index, component) in components.iter().enumerate() {
        if index + 1 == components.len() {
            break;
        }
        current.push(component.as_os_str());

        match fs::symlink_metadata(&current) {
            Ok(meta) if meta.file_type().is_symlink() => {
                match fs::metadata(&current) {
                    Ok(followed) if followed.is_dir() => continue,
                    _ => {
                        let healable = symlink_destination(&current)
                            .map(|destination| is_within(&destination, modules_dir))
                            .unwrap_or(false);
                        return Some(ParentBlocker {
                            path: current,
                            healable,
                            reason: "parent path is blocked by a symlink".to_string(),
                        });
                    }
                }
            }
            Ok(meta) if meta.is_dir() => continue,
            Ok(_) => {
                return Some(ParentBlocker {
                    path: current,
                    healable: false,
                    reason: "parent path is not a directory".to_string(),
                });
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return None,
            Err(err) => {
                return Some(ParentBlocker {
                    path: current,
                    healable: false,
                    reason: format!("cannot inspect parent path: {}", err),
                });
            }
        }
    }

    None
}

fn compile_ignore(patterns: &[String], warnings: &mut Vec<String>) -> Vec<glob::Pattern> {
    let mut compiled = Vec::new();
    for pattern in patterns {
        match glob::Pattern::new(pattern) {
            Ok(pattern) => compiled.push(pattern),
            Err(err) => warnings.push(format!("invalid ignore glob '{}': {}", pattern, err)),
        }
    }
    compiled
}

fn is_ignored(relative: &Path, patterns: &[glob::Pattern]) -> bool {
    if patterns.is_empty() {
        return false;
    }
    let relative = relative.to_string_lossy().replace('\\', "/");
    let name = Path::new(&relative)
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    patterns
        .iter()
        .any(|pattern| pattern.matches(&relative) || pattern.matches(&name))
}

fn manual_link_command(target: &Path, source: &Path) -> String {
    format!(
        "ln -sfn -- '{}' '{}'",
        source.display(),
        target.display()
    )
}

fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| path.display().to_string())
}

/// Adopt symlinks that already point into the config modules directory so the
/// first run after upgrading does not report churn.
pub fn adopt_matching_links(
    manifest: &Manifest,
    state: &mut DotfilesState,
    modules_dir: &Path,
    all_module_links: bool,
) -> usize {
    let modules_dir = fs::canonicalize(modules_dir)
        .unwrap_or_else(|_| normalize_lexical(modules_dir));
    let mut adopted = 0;

    for entry in &manifest.entries {
        if state.managed_for(&entry.target).is_some() {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&entry.target) else {
            continue;
        };
        if !meta.file_type().is_symlink() {
            continue;
        }

        let matches_entry = fs::canonicalize(&entry.target)
            .ok()
            .as_deref()
            .map(|real| real == entry.source.as_path())
            .unwrap_or(false);
        let destination = symlink_destination_real(&entry.target);
        let module_owned = destination
            .as_deref()
            .map(|path| is_within(path, &modules_dir))
            .unwrap_or(false);

        if !matches_entry && !(all_module_links && module_owned) {
            continue;
        }

        let source = if matches_entry {
            entry.source.clone()
        } else {
            destination.unwrap_or_else(|| entry.source.clone())
        };
        state.upsert_managed(ManagedDotfile {
            target: entry.target.to_string_lossy().to_string(),
            source: source.to_string_lossy().to_string(),
            mode: entry.mode.as_str().to_string(),
            module: entry.module.clone(),
            linked_at: chrono::Utc::now().to_rfc3339(),
            hash: None,
        });
        adopted += 1;
    }

    adopted
}

#[derive(Debug, Default)]
pub struct ApplyReport {
    pub created: usize,
    pub updated: usize,
    pub skipped: usize,
    pub backups: usize,
    pub healed: usize,
    pub conflicts: Vec<String>,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

impl ApplyReport {
    pub fn from_plan(plan: &Plan) -> Self {
        let mut report = Self::default();
        for action in &plan.actions {
            match action.kind {
                ActionKind::Create | ActionKind::ReplaceLink | ActionKind::BackupThenLink => {
                    report.created += 1;
                }
                ActionKind::HealParent => report.healed += 1,
                ActionKind::Skip => report.skipped += 1,
                ActionKind::Conflict => report.conflicts.push(format!(
                    "{}: {}",
                    action.target.display(),
                    action.reason
                )),
            }
        }
        report.warnings = plan.warnings.clone();
        report
    }

    pub fn has_changes(&self) -> bool {
        self.created > 0 || self.updated > 0 || self.backups > 0 || self.healed > 0
    }
}

pub fn execute_plan(
    paths: &ConfigPaths,
    state: &mut DotfilesState,
    plan: &Plan,
    json: bool,
) -> Result<ApplyReport> {
    let mut report = ApplyReport::default();
    report.warnings = plan.warnings.clone();
    let modules_root = modules_dir(paths);

    for action in &plan.actions {
        match action.kind {
            ActionKind::Skip => {
                report.skipped += 1;
                if !action.is_dir && state.managed_for(&action.target).is_none() {
                    let owned = fs::symlink_metadata(&action.target)
                        .map(|meta| meta.file_type().is_symlink())
                        .unwrap_or(false)
                        && (fs::canonicalize(&action.target)
                            .ok()
                            .as_deref()
                            .map(|real| real == action.source.as_path())
                            .unwrap_or(false)
                            || symlink_destination_real(&action.target)
                                .as_deref()
                                .map(|destination| is_within(destination, &modules_root))
                                .unwrap_or(false));
                    if owned {
                        state.upsert_managed(ManagedDotfile {
                            target: action.target.to_string_lossy().to_string(),
                            source: action.source.to_string_lossy().to_string(),
                            mode: action.mode.as_str().to_string(),
                            module: action.module.clone(),
                            linked_at: chrono::Utc::now().to_rfc3339(),
                            hash: None,
                        });
                        state::save_state(paths, state)?;
                    }
                }
            }
            ActionKind::Conflict => {
                report.conflicts.push(format!(
                    "{}: {}",
                    action.target.display(),
                    action.reason
                ));
                if !json {
                    println!(
                        "  {} {}: {}",
                        "!".yellow(),
                        action.target.display(),
                        action.reason
                    );
                    if let Some(manual) = &action.manual {
                        println!("      {} {}", "manual:".dimmed(), manual);
                    }
                }
            }
            ActionKind::HealParent => {
                for parent in &action.heal_parents {
                    heal_parent(parent, &modules_root)?;
                }
                if let Some(parent) = action.target.parent() {
                    fs::create_dir_all(parent).with_context(|| {
                        format!("Failed to create parent directory: {}", parent.display())
                    })?;
                }
                ensure_target_absent(&action.target)?;
                ensure_safe_to_replace(state, action)?;
                materialize(state, action, json)?;
                report.healed += 1;
                state::save_state(paths, state)?;
            }
            ActionKind::Create | ActionKind::ReplaceLink | ActionKind::BackupThenLink => {
                let was_managed = state.managed_for(&action.target).is_some();

                if action.kind == ActionKind::BackupThenLink {
                    let was_dir = is_real_dir(&action.target);
                    let record = backup::create_backup(
                        &paths.state_dir,
                        &action.target,
                        &action.module,
                        "dotfile conflict",
                    )?;
                    if !json {
                        println!(
                            "  {} Backing up existing {}: {}",
                            "↑".yellow(),
                            if was_dir { "directory" } else { "file" },
                            action.target.display()
                        );
                    }
                    state.record_backup(record);
                    report.backups += 1;
                    // Persist the backup record before the target is replaced.
                    state::save_state(paths, state)?;
                    ensure_target_absent(&action.target)?;
                }

                ensure_safe_to_replace(state, action)?;
                materialize(state, action, json)?;
                if was_managed {
                    report.updated += 1;
                } else {
                    report.created += 1;
                }
                state::save_state(paths, state)?;
            }
        }
    }

    Ok(report)
}

/// Refuse to overwrite a real path that the planner did not classify as a
/// backup, which protects against races and planner bugs.
fn ensure_safe_to_replace(state: &DotfilesState, action: &PlannedAction) -> Result<()> {
    if action.kind == ActionKind::BackupThenLink || action.is_dir {
        return Ok(());
    }
    let Ok(meta) = fs::symlink_metadata(&action.target) else {
        return Ok(());
    };
    if meta.file_type().is_symlink() {
        return Ok(());
    }
    if action.mode == DotfileMode::Copy {
        let owned = state
            .managed_for(&action.target)
            .map(|managed| {
                managed.mode == "copy"
                    && managed.hash.as_ref() == state::content_hash(&action.target).ok().as_ref()
            })
            .unwrap_or(false);
        if owned {
            return Ok(());
        }
    }
    anyhow::bail!(
        "refusing to replace {}: it is not a symlink and no backup was planned",
        action.target.display()
    )
}

fn modules_dir(paths: &ConfigPaths) -> PathBuf {
    let modules_dir = paths.modules_dir();
    fs::canonicalize(&modules_dir).unwrap_or_else(|_| normalize_lexical(&modules_dir))
}

fn materialize(
    state: &mut DotfilesState,
    action: &PlannedAction,
    json: bool,
) -> Result<()> {
    if action.is_dir {
        if action.kind == ActionKind::ReplaceLink {
            let meta = fs::symlink_metadata(&action.target).with_context(|| {
                format!(
                    "Failed to inspect tree directory target: {}",
                    action.target.display()
                )
            })?;
            if !meta.file_type().is_symlink() {
                anyhow::bail!(
                    "refusing to replace non-symlink {} with a tree directory",
                    action.target.display()
                );
            }
            fs::remove_file(&action.target).with_context(|| {
                format!(
                    "Failed to remove stale tree symlink {}",
                    action.target.display()
                )
            })?;
        } else if action.kind == ActionKind::Create {
            if let Ok(meta) = fs::symlink_metadata(&action.target) {
                if meta.file_type().is_symlink() || !meta.is_dir() {
                    anyhow::bail!(
                        "refusing to create tree directory over existing path {}",
                        action.target.display()
                    );
                }
            }
        }
        fs::create_dir_all(&action.target).with_context(|| {
            format!(
                "Failed to create tree directory: {}",
                action.target.display()
            )
        })?;
        if !json {
            println!(
                "  {} {} (directory)",
                "→".green(),
                action.target.display()
            );
        }
        return Ok(());
    }

    match action.mode {
        DotfileMode::Copy => write_copy_atomic(&action.source, &action.target)?,
        DotfileMode::Link | DotfileMode::Tree => {
            atomic_symlink(&action.source, &action.target)?
        }
    }

    let hash = if action.mode == DotfileMode::Copy {
        Some(state::content_hash(&action.source)?)
    } else {
        None
    };
    state.upsert_managed(ManagedDotfile {
        target: action.target.to_string_lossy().to_string(),
        source: action.source.to_string_lossy().to_string(),
        mode: action.mode.as_str().to_string(),
        module: action.module.clone(),
        linked_at: chrono::Utc::now().to_rfc3339(),
        hash,
    });

    if !json {
        println!(
            "  {} {} -> {}",
            "→".green(),
            display_name(&action.target),
            action.source.display()
        );
    }

    Ok(())
}

fn ensure_target_absent(target: &Path) -> Result<()> {
    if fs::symlink_metadata(target).is_ok() {
        anyhow::bail!(
            "target {} appeared while applying; re-run after inspecting it",
            target.display()
        );
    }
    Ok(())
}

fn is_real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|meta| meta.is_dir() && !meta.file_type().is_symlink())
        .unwrap_or(false)
}

fn heal_parent(parent: &Path, modules_dir: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(parent)
        .with_context(|| format!("Failed to inspect parent {}", parent.display()))?;
    if meta.is_dir() {
        return Ok(());
    }
    if !meta.file_type().is_symlink() {
        anyhow::bail!(
            "refusing to heal {} because it is not a symlink",
            parent.display()
        );
    }
    let destination = symlink_destination(parent)
        .with_context(|| format!("Failed to read symlink {}", parent.display()))?;
    if !is_within(&destination, modules_dir) {
        anyhow::bail!(
            "refusing to remove foreign symlink {} (points to {})",
            parent.display(),
            destination.display()
        );
    }

    fs::remove_file(parent)
        .with_context(|| format!("Failed to remove stale symlink {}", parent.display()))?;
    fs::create_dir_all(parent)
        .with_context(|| format!("Failed to recreate directory {}", parent.display()))?;
    Ok(())
}

pub fn atomic_symlink(source: &Path, target: &Path) -> Result<()> {
    let parent = target
        .parent()
        .with_context(|| format!("Target has no parent: {}", target.display()))?;
    fs::create_dir_all(parent)
        .with_context(|| format!("Failed to create parent directory: {}", parent.display()))?;

    let temp = temp_sibling(target);
    unix_fs::symlink(source, &temp).with_context(|| {
        format!(
            "Failed to create symlink {} -> {}",
            temp.display(),
            source.display()
        )
    })?;

    match fs::rename(&temp, target) {
        Ok(()) => Ok(()),
        Err(err) => {
            let _ = fs::remove_file(&temp);
            Err(err).with_context(|| {
                format!(
                    "Failed to replace {} with a symlink to {}",
                    target.display(),
                    source.display()
                )
            })
        }
    }
}

pub fn write_copy_atomic(source: &Path, target: &Path) -> Result<()> {
    let parent = target
        .parent()
        .with_context(|| format!("Target has no parent: {}", target.display()))?;
    fs::create_dir_all(parent)
        .with_context(|| format!("Failed to create parent directory: {}", parent.display()))?;

    let temp = temp_sibling(target);
    fs::copy(source, &temp).with_context(|| {
        format!(
            "Failed to copy {} to temporary file {}",
            source.display(),
            temp.display()
        )
    })?;
    if let Ok(meta) = fs::metadata(source) {
        let _ = fs::set_permissions(&temp, meta.permissions());
    }

    match fs::rename(&temp, target) {
        Ok(()) => Ok(()),
        Err(err) => {
            let _ = fs::remove_file(&temp);
            Err(err).with_context(|| {
                format!(
                    "Failed to replace {} with a copy of {}",
                    target.display(),
                    source.display()
                )
            })
        }
    }
}

fn temp_sibling(target: &Path) -> PathBuf {
    let parent = target.parent().unwrap_or(Path::new("."));
    let mut name = std::ffi::OsString::from(".dcli-tmp.");
    name.push(target.file_name().unwrap_or_default());
    name.push(format!(
        ".{}.{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default()
    ));
    parent.join(name)
}

/// Remove a path only when it is owned by dotfile management.
pub fn remove_owned_target(
    target: &Path,
    managed: &ManagedDotfile,
    modules_dir: &Path,
) -> Result<bool> {
    match fs::symlink_metadata(target) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(true),
        Err(err) => {
            return Err(err)
                .with_context(|| format!("Failed to inspect target {}", target.display()));
        }
        Ok(meta) if meta.file_type().is_symlink() => {
            let matches_source = fs::canonicalize(target)
                .ok()
                .as_deref()
                .map(|real| real == Path::new(&managed.source))
                .unwrap_or(false);
            let module_owned = symlink_destination_real(target)
                .as_deref()
                .map(|destination| is_within(destination, modules_dir))
                .unwrap_or(false);
            if !matches_source && !module_owned {
                return Ok(false);
            }
            fs::remove_file(target)
                .with_context(|| format!("Failed to remove symlink {}", target.display()))?;
            Ok(true)
        }
        Ok(meta) if meta.is_dir() => Ok(false),
        Ok(_) => {
            if managed.mode == "copy" {
                let live = state::content_hash(target).ok();
                if managed.hash.as_ref() == live.as_ref() {
                    fs::remove_file(target).with_context(|| {
                        format!("Failed to remove copy {}", target.display())
                    })?;
                    return Ok(true);
                }
            }
            Ok(false)
        }
    }
}

/// Replaceability check used before restoring a backup.
pub fn target_matches_managed(
    target: &Path,
    managed: Option<&ManagedDotfile>,
    modules_dir: &Path,
) -> bool {
    let Some(managed) = managed else {
        return !backup::path_exists(target);
    };

    match fs::symlink_metadata(target) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => true,
        Err(_) => false,
        Ok(meta) if meta.file_type().is_symlink() => {
            fs::canonicalize(target)
                .ok()
                .as_deref()
                .map(|real| real == Path::new(&managed.source))
                .unwrap_or(false)
                || symlink_destination_real(target)
                    .as_deref()
                    .map(|destination| is_within(destination, modules_dir))
                    .unwrap_or(false)
        }
        Ok(meta) if meta.is_dir() => false,
        Ok(_) => {
            if managed.mode == "copy" {
                let live = state::content_hash(target).ok();
                managed.hash.as_ref() == live.as_ref()
            } else {
                false
            }
        }
    }
}
