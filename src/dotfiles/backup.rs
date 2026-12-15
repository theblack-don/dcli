use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::ffi::OsStr;
use std::fs;
use std::io::Read;
use std::os::unix::fs as unix_fs;
use std::path::{Component, Path, PathBuf};

use super::state::BackupRecord;

pub const BACKUP_DIR: &str = "dotfiles-backups";
const BACKUP_MANIFEST: &str = "manifest.yaml";

pub fn store_root(state_dir: &Path) -> PathBuf {
    state_dir.join(BACKUP_DIR)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupManifest {
    #[serde(default = "manifest_version")]
    pub version: u32,
    #[serde(default)]
    pub entries: Vec<BackupManifestEntry>,
}

fn manifest_version() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupManifestEntry {
    pub target: String,
    /// Payload path relative to the backup set directory.
    pub stored: String,
    #[serde(default)]
    pub module: String,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub legacy: bool,
}

/// Move an existing real path into the central backup store.
pub fn create_backup(
    state_dir: &Path,
    target: &Path,
    module: &str,
    reason: &str,
) -> Result<BackupRecord> {
    let root = store_root(state_dir);
    fs::create_dir_all(&root)
        .with_context(|| format!("Failed to create backup root: {}", root.display()))?;

    let set_dir = unique_set_dir(&root);
    fs::create_dir_all(&set_dir)
        .with_context(|| format!("Failed to create backup set: {}", set_dir.display()))?;

    let relative = sanitized_relative(target);
    let stored = set_dir.join(&relative);
    if let Some(parent) = stored.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create backup path: {}", parent.display()))?;
    }

    let created_at = chrono::Utc::now().to_rfc3339();
    let manifest = BackupManifest {
        version: 1,
        entries: vec![BackupManifestEntry {
            target: target.to_string_lossy().to_string(),
            stored: relative.to_string_lossy().to_string(),
            module: module.to_string(),
            reason: reason.to_string(),
            created_at: created_at.clone(),
            legacy: false,
        }],
    };
    write_manifest(&set_dir, &manifest)?;

    if let Err(err) = move_path(target, &stored) {
        let _ = fs::remove_dir_all(&set_dir);
        return Err(err).with_context(|| {
            format!(
                "Failed to move {} into backup store {}",
                target.display(),
                stored.display()
            )
        });
    }

    Ok(BackupRecord {
        target: target.to_string_lossy().to_string(),
        path: stored.to_string_lossy().to_string(),
        module: module.to_string(),
        reason: reason.to_string(),
        created_at,
        legacy: false,
    })
}

/// Record an existing sibling `*.backup.<ts>` path without moving it.
pub fn import_legacy_backup(
    target: &Path,
    stored: &Path,
    module: &str,
    reason: &str,
) -> Result<BackupRecord> {
    if !stored.exists() && !stored.is_symlink() {
        anyhow::bail!("legacy backup does not exist: {}", stored.display());
    }

    Ok(BackupRecord {
        target: target.to_string_lossy().to_string(),
        path: stored.to_string_lossy().to_string(),
        module: module.to_string(),
        reason: reason.to_string(),
        created_at: chrono::Utc::now().to_rfc3339(),
        legacy: true,
    })
}

/// Restore a backup payload. The caller is responsible for verifying that the
/// target did not change since the backup and for clearing the target path.
pub fn restore_record(state_dir: &Path, record: &BackupRecord) -> Result<()> {
    let stored = PathBuf::from(&record.path);
    let target = PathBuf::from(&record.target);

    if !stored.exists() && !stored.is_symlink() {
        anyhow::bail!("backup payload is missing: {}", stored.display());
    }
    if target.exists() || target.is_symlink() {
        anyhow::bail!(
            "refusing to restore {} while the target still exists",
            target.display()
        );
    }

    // Replay the set manifest when one exists so a stale state record cannot
    // point at the wrong payload.
    let set_dir = store_root(state_dir).join(backup_id(state_dir, record));
    if set_dir.join(BACKUP_MANIFEST).exists() {
        let manifest = load_manifest(&set_dir)?;
        let entry = manifest
            .entries
            .iter()
            .find(|entry| entry.target == record.target)
            .with_context(|| {
                format!(
                    "backup manifest {} has no entry for {}",
                    set_dir.join(BACKUP_MANIFEST).display(),
                    record.target
                )
            })?;
        let manifest_stored = set_dir.join(&entry.stored);
        if manifest_stored != stored {
            anyhow::bail!(
                "backup manifest for {} points at {}, but state records {}",
                record.target,
                manifest_stored.display(),
                stored.display()
            );
        }
    }

    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create parent directory: {}", parent.display()))?;
    }

    move_path(&stored, &target)
        .with_context(|| format!("Failed to restore {} to {}", stored.display(), target.display()))
}

/// Backup set id shown by `dotfiles restore --list`.
pub fn backup_id(state_dir: &Path, record: &BackupRecord) -> String {
    let root = store_root(state_dir);
    let path = PathBuf::from(&record.path);
    path.strip_prefix(&root)
        .ok()
        .and_then(|relative| relative.components().next())
        .and_then(|component| component.as_os_str().to_str())
        .map(|value| value.to_string())
        .unwrap_or_else(|| "legacy".to_string())
}

pub fn load_manifest(set_dir: &Path) -> Result<BackupManifest> {
    let path = set_dir.join(BACKUP_MANIFEST);
    let content = fs::read_to_string(&path)
        .with_context(|| format!("Failed to read backup manifest: {}", path.display()))?;
    serde_yaml::from_str(&content)
        .with_context(|| format!("Failed to parse backup manifest: {}", path.display()))
}

fn write_manifest(set_dir: &Path, manifest: &BackupManifest) -> Result<()> {
    let yaml = serde_yaml::to_string(manifest).context("Failed to serialize backup manifest")?;
    super::state::atomic_write(&set_dir.join(BACKUP_MANIFEST), yaml.as_bytes())
}

fn unique_set_dir(root: &Path) -> PathBuf {
    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let pid = std::process::id();
    let mut candidate = root.join(format!("{}-{}", stamp, pid));
    let mut counter = 1;
    while candidate.exists() {
        candidate = root.join(format!("{}-{}-{}", stamp, pid, counter));
        counter += 1;
    }
    candidate
}

fn sanitized_relative(path: &Path) -> PathBuf {
    let mut relative = PathBuf::new();
    for component in path.components() {
        match component {
            Component::RootDir | Component::Prefix(_) | Component::CurDir => {}
            Component::ParentDir => relative.push("__parent__"),
            Component::Normal(name) => relative.push(sanitize_component(name)),
        }
    }
    if relative.as_os_str().is_empty() {
        relative.push("root");
    }
    relative
}

fn sanitize_component(name: &OsStr) -> String {
    let lossy = name.to_string_lossy();
    let mut sanitized = String::with_capacity(lossy.len());
    for character in lossy.chars() {
        if character.is_ascii_alphanumeric()
            || character == '.'
            || character == '_'
            || character == '-'
        {
            sanitized.push(character);
        } else {
            sanitized.push('_');
        }
    }
    if sanitized.is_empty() || sanitized == "." || sanitized == ".." {
        sanitized = "_".to_string();
    }
    sanitized
}

/// Move a path across filesystems by copying, verifying, then removing.
pub fn move_path(source: &Path, destination: &Path) -> Result<()> {
    match fs::rename(source, destination) {
        Ok(()) => Ok(()),
        Err(err) if is_cross_device(&err) => {
            copy_path(source, destination)?;
            verify_copy(source, destination)?;
            remove_path(source)?;
            Ok(())
        }
        Err(err) => Err(err).with_context(|| {
            format!(
                "Failed to move {} to {}",
                source.display(),
                destination.display()
            )
        }),
    }
}

fn is_cross_device(err: &std::io::Error) -> bool {
    // EXDEV on Linux; std's CrossesDevices kind is newer than the project MSRV.
    err.raw_os_error() == Some(18)
}

fn copy_path(source: &Path, destination: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(source)
        .with_context(|| format!("Failed to inspect {}", source.display()))?;

    if meta.file_type().is_symlink() {
        let link = fs::read_link(source)
            .with_context(|| format!("Failed to read symlink {}", source.display()))?;
        unix_fs::symlink(&link, destination)
            .with_context(|| format!("Failed to copy symlink to {}", destination.display()))?;
        return Ok(());
    }

    if meta.is_dir() {
        fs::create_dir_all(destination)
            .with_context(|| format!("Failed to create {}", destination.display()))?;
        for entry in fs::read_dir(source)
            .with_context(|| format!("Failed to read {}", source.display()))?
        {
            let entry = entry?;
            copy_path(&entry.path(), &destination.join(Path::new(&entry.file_name())))?;
        }
        return Ok(());
    }

    fs::copy(source, destination).with_context(|| {
        format!(
            "Failed to copy {} to {}",
            source.display(),
            destination.display()
        )
    })?;
    let _ = fs::set_permissions(destination, meta.permissions());
    Ok(())
}

fn verify_copy(source: &Path, destination: &Path) -> Result<()> {
    let source_meta = fs::symlink_metadata(source)?;
    let destination_meta = fs::symlink_metadata(destination)?;

    if source_meta.file_type().is_symlink() {
        let source_link = fs::read_link(source)?;
        let destination_link = fs::read_link(destination)?;
        if source_link != destination_link {
            anyhow::bail!(
                "copy verification failed for symlink {}",
                destination.display()
            );
        }
        return Ok(());
    }

    if source_meta.is_dir() {
        if !destination_meta.is_dir() {
            anyhow::bail!("copy verification failed: {} is not a directory", destination.display());
        }
        let mut names = Vec::new();
        for entry in fs::read_dir(source)? {
            names.push(entry?.file_name());
        }
        names.sort();
        for name in names {
            let name = Path::new(&name);
            verify_copy(&source.join(name), &destination.join(name))?;
        }
        return Ok(());
    }

    if source_meta.len() != destination_meta.len() {
        anyhow::bail!(
            "copy verification failed: size mismatch for {}",
            destination.display()
        );
    }

    let mut source_file = fs::File::open(source)?;
    let mut destination_file = fs::File::open(destination)?;
    let mut source_buffer = [0u8; 8192];
    let mut destination_buffer = [0u8; 8192];
    loop {
        let source_read = source_file.read(&mut source_buffer)?;
        let destination_read = destination_file.read(&mut destination_buffer)?;
        if source_read != destination_read {
            anyhow::bail!(
                "copy verification failed: read mismatch for {}",
                destination.display()
            );
        }
        if source_read == 0 {
            break;
        }
        if source_buffer[..source_read] != destination_buffer[..destination_read] {
            anyhow::bail!(
                "copy verification failed: content mismatch for {}",
                destination.display()
            );
        }
    }

    Ok(())
}

pub fn remove_path(path: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(path)
        .with_context(|| format!("Failed to inspect {}", path.display()))?;
    if meta.is_dir() && !meta.file_type().is_symlink() {
        fs::remove_dir_all(path)
            .with_context(|| format!("Failed to remove directory {}", path.display()))
    } else {
        fs::remove_file(path).with_context(|| format!("Failed to remove {}", path.display()))
    }
}

/// True when the path exists, including dangling symlinks.
pub fn path_exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}
