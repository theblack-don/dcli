use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::ConfigPaths;

pub const STATE_VERSION: u32 = 2;

/// Dotfiles state. Version 1 only had `backed_up`; version 2 adds ownership
/// and the central backup store.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DotfilesState {
    /// Version 1 state files have no version field (deserialized as 0).
    #[serde(default)]
    pub version: u32,

    #[serde(default)]
    pub managed: Vec<ManagedDotfile>,

    #[serde(default)]
    pub backups: Vec<BackupRecord>,

    /// Legacy v1 list, kept for one release so older dcli versions can still
    /// read state written by this version.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub backed_up: Vec<BackedUpDotfile>,
}

impl Default for DotfilesState {
    fn default() -> Self {
        Self {
            version: STATE_VERSION,
            managed: Vec::new(),
            backups: Vec::new(),
            backed_up: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManagedDotfile {
    pub target: String,
    pub source: String,
    #[serde(default = "default_link_mode")]
    pub mode: String,
    #[serde(default)]
    pub module: String,
    #[serde(default)]
    pub linked_at: String,
    /// Content fingerprint for copy mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
}

fn default_link_mode() -> String {
    "link".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupRecord {
    pub target: String,
    pub path: String,
    #[serde(default)]
    pub module: String,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub legacy: bool,
}

/// Version 1 backup record, retained for downgrade compatibility.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackedUpDotfile {
    pub target: String,
    pub backup: String,
    pub module: String,
    pub backed_up_at: String,
}

impl DotfilesState {
    pub fn managed_for(&self, target: &Path) -> Option<&ManagedDotfile> {
        let target = target.to_string_lossy();
        let target: &str = &target;
        self.managed
            .iter()
            .find(|managed| managed.target == target)
    }

    pub fn managed_index(&self, target: &Path) -> Option<usize> {
        let target = target.to_string_lossy();
        let target: &str = &target;
        self.managed
            .iter()
            .position(|managed| managed.target == target)
    }

    pub fn upsert_managed(&mut self, managed: ManagedDotfile) {
        self.managed.retain(|existing| existing.target != managed.target);
        self.managed.push(managed);
    }

    pub fn remove_managed(&mut self, target: &Path) -> Option<ManagedDotfile> {
        let index = self.managed_index(target)?;
        Some(self.managed.remove(index))
    }

    pub fn record_backup(&mut self, record: BackupRecord) {
        if !self
            .backed_up
            .iter()
            .any(|legacy| legacy.target == record.target && legacy.backup == record.path)
        {
            self.backed_up.push(BackedUpDotfile {
                target: record.target.clone(),
                backup: record.path.clone(),
                module: record.module.clone(),
                backed_up_at: record.created_at.clone(),
            });
        }
        self.backups.push(record);
    }

    pub fn remove_backup(&mut self, target: &str, path: &str) {
        self.backups
            .retain(|record| !(record.target == target && record.path == path));
        self.backed_up
            .retain(|record| !(record.target == target && record.backup == path));
    }
}

pub fn state_file(paths: &ConfigPaths) -> PathBuf {
    paths.state_dir.join("dotfiles-state.yaml")
}

pub fn load_state(paths: &ConfigPaths) -> Result<DotfilesState> {
    let file = state_file(paths);
    if !file.exists() {
        return Ok(DotfilesState::default());
    }

    let content = fs::read_to_string(&file)
        .with_context(|| format!("Failed to read dotfiles state: {}", file.display()))?;
    let mut state: DotfilesState = serde_yaml::from_str(&content)
        .with_context(|| format!("Failed to parse dotfiles state: {}", file.display()))?;

    if state.version == 0 {
        state.version = 1;
    }
    if state.version < STATE_VERSION {
        migrate_v1(&mut state);
        state.version = STATE_VERSION;
    } else if state.backups.is_empty() && !state.backed_up.is_empty() {
        // A downgraded writer may leave only the legacy list behind.
        migrate_v1(&mut state);
    }

    Ok(state)
}

/// Convert v1 backup records into v2 records without touching the files.
fn migrate_v1(state: &mut DotfilesState) {
    let mut known: HashSet<(String, String)> = state
        .backups
        .iter()
        .map(|record| (record.target.clone(), record.path.clone()))
        .collect();

    for legacy in state.backed_up.clone() {
        if !known.insert((legacy.target.clone(), legacy.backup.clone())) {
            continue;
        }
        state.backups.push(BackupRecord {
            target: legacy.target.clone(),
            path: legacy.backup.clone(),
            module: legacy.module.clone(),
            reason: "v1-state".to_string(),
            created_at: legacy.backed_up_at.clone(),
            legacy: true,
        });
    }
}

pub fn save_state(paths: &ConfigPaths, state: &DotfilesState) -> Result<()> {
    fs::create_dir_all(&paths.state_dir).with_context(|| {
        format!(
            "Failed to create dotfiles state directory: {}",
            paths.state_dir.display()
        )
    })?;

    let mut state = state.clone();
    sync_legacy_records(&mut state);

    let yaml = serde_yaml::to_string(&state).context("Failed to serialize dotfiles state")?;
    atomic_write(&state_file(paths), yaml.as_bytes())
}

fn sync_legacy_records(state: &mut DotfilesState) {
    let backups = state.backups.clone();
    state.backed_up.retain(|legacy| {
        backups
            .iter()
            .any(|record| record.target == legacy.target && record.path == legacy.backup)
    });

    let mut known: HashSet<(String, String)> = state
        .backed_up
        .iter()
        .map(|legacy| (legacy.target.clone(), legacy.backup.clone()))
        .collect();
    for record in &backups {
        if known.insert((record.target.clone(), record.path.clone())) {
            state.backed_up.push(BackedUpDotfile {
                target: record.target.clone(),
                backup: record.path.clone(),
                module: record.module.clone(),
                backed_up_at: record.created_at.clone(),
            });
        }
    }
}

/// Write a file atomically by renaming a sibling temporary file.
pub fn atomic_write(path: &Path, contents: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .with_context(|| format!("Path has no parent: {}", path.display()))?;
    fs::create_dir_all(parent)
        .with_context(|| format!("Failed to create directory: {}", parent.display()))?;

    let temp = temp_sibling(path);
    {
        let mut file = fs::File::create(&temp)
            .with_context(|| format!("Failed to create temporary file: {}", temp.display()))?;
        file.write_all(contents)
            .with_context(|| format!("Failed to write temporary file: {}", temp.display()))?;
        file.sync_all().ok();
    }

    match fs::rename(&temp, path) {
        Ok(()) => Ok(()),
        Err(err) => {
            let _ = fs::remove_file(&temp);
            Err(err).with_context(|| format!("Failed to replace {}", path.display()))
        }
    }
}

fn temp_sibling(path: &Path) -> PathBuf {
    let parent = path.parent().unwrap_or(Path::new("."));
    let mut name = std::ffi::OsString::from(".dcli-tmp.");
    name.push(path.file_name().unwrap_or_default());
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

/// FNV-1a fingerprint. No dependency is needed and byte comparisons catch
/// local edits; this is not a security primitive.
pub fn content_hash(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path)
        .with_context(|| format!("Failed to open file for hashing: {}", path.display()))?;
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut buffer = [0u8; 8192];
    loop {
        let read = file
            .read(&mut buffer)
            .with_context(|| format!("Failed to read file: {}", path.display()))?;
        if read == 0 {
            break;
        }
        for byte in &buffer[..read] {
            hash ^= *byte as u64;
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    Ok(format!("fnv1a64:{:016x}", hash))
}

/// Advisory lock for mutating dotfile operations. The lock is a PID file;
/// stale locks are reclaimed when the recorded process is gone.
pub struct StateLock {
    path: PathBuf,
}

impl StateLock {
    pub fn acquire(paths: &ConfigPaths) -> Result<Self> {
        fs::create_dir_all(&paths.state_dir).with_context(|| {
            format!(
                "Failed to create state directory: {}",
                paths.state_dir.display()
            )
        })?;
        let path = paths.state_dir.join("dotfiles.lock");

        for _ in 0..2 {
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(mut file) => {
                    writeln!(file, "{}", std::process::id()).ok();
                    return Ok(Self { path });
                }
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                    if lock_is_live(&path) {
                        let owner = fs::read_to_string(&path).unwrap_or_default();
                        anyhow::bail!(
                            "another dotfiles operation is running (pid {})",
                            owner.trim()
                        );
                    }
                    let _ = fs::remove_file(&path);
                }
                Err(err) => {
                    return Err(err).with_context(|| {
                        format!("Failed to create dotfiles lock: {}", path.display())
                    });
                }
            }
        }

        anyhow::bail!(
            "Failed to acquire dotfiles lock after removing a stale lock: {}",
            path.display()
        )
    }
}

fn lock_is_live(path: &Path) -> bool {
    let Ok(contents) = fs::read_to_string(path) else {
        return false;
    };
    let Ok(pid) = contents.trim().parse::<u32>() else {
        return false;
    };
    Path::new(&format!("/proc/{}", pid)).exists()
}

impl Drop for StateLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}
