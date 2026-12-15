# Dotfiles

dcli manages dotfiles as an owned set of links and copies. State records what
dcli created so later runs can tell "dcli's link" apart from "a real file the
user edited".

## Ownership rules

- A symlink is **owned** when it resolves under `config/modules/`. dcli may
  replace or remove it.
- A target is **managed** when it appears in
  `state/hosts/<host>/dotfiles-state.yaml`.
- A real file or directory is never removed without a completed backup.
- A symlink that points anywhere else is **foreign**. dcli reports a conflict
  and does not touch it unless `--force` is passed.
- Targets must be inside `$HOME`. Source and target may not alias, and targets
  may not overlap with each other (one target inside another).
- `apply` replaces links atomically: a temporary symlink (or copy) is created
  next to the target and renamed over it. There is no unlink-then-create gap.

## Modes

| Mode | Behavior |
| --- | --- |
| `link` (default) | Symlink the source to the target. |
| `tree` | Create real directories at the target and symlink only the leaf files. `ignore` globs skip paths relative to the source directory. |
| `copy` | Write a real copy. State records a content fingerprint; apply refuses to overwrite local edits unless `--force`. Copy sources must be regular files. |

Copy mode does not use a cryptographic hash. A 64-bit FNV-1a fingerprint over
the file bytes is enough to detect local edits; it is not a security boundary.

## Conflict policies

`on_conflict` applies when a real path already exists at a target:

| Value | Behavior |
| --- | --- |
| `backup` (default) | Move the real path into the central backup store, then link/copy. |
| `abort` | Report a conflict with the manual command to resolve it. |

A foreign symlink is always a conflict under the default policy. Use
`dcli dotfiles apply --force` to replace it, or remove it yourself. `--force`
also overwrites copy-mode local edits after backing them up (unless
`on_conflict: abort` is set).

`--no-backup` turns every real-path replacement into a conflict. dcli will not
delete a real path that it could not back up.

## Commands

```bash
dcli dotfiles status [--exit-code] [--json]
dcli dotfiles diff [--json]
dcli dotfiles apply [--dry-run] [--json] [--force] [--no-backup] [--adopt-links]
dcli dotfiles adopt <target>
dcli dotfiles unlink [target...] [--restore-backup]
dcli dotfiles restore [--list | <backup-id>] [--force]
dcli dotfiles doctor [--fix] [--import-legacy-backups] [--json]
dcli dotfiles list [--json]
```

`--json` is the global flag and may appear after the subcommand.

Exit codes:

| Code | Meaning |
| --- | --- |
| `0` | Clean, or the operation completed without unresolved issues. |
| `1` | Drift or conflicts (with `status --exit-code`, `diff`, `apply`, `unlink`, `doctor`). |
| `2` | Configuration or state error. |

`apply --dry-run` exits 1 when changes would be made, so it can be used as a
check in scripts.

### status / diff

`status` loads the manifest and builds the same plan that `apply` would use,
without writing anything. It reports synced, drift, and conflict counts plus
recorded backups. `diff` additionally prints the expected and actual state for
every target.

### apply

The plan is computed before any mutation. A manifest error (missing link/tree
source, outside-home target, overlap, alias) aborts the run with every error
listed. A missing copy-mode source is a warning plus a conflict so `adopt` can
create the source from the live file. Per-target conflicts do not block other
targets; apply completes the safe work and exits 1.

Existing dcli links are adopted into state on the first run after upgrading, so
there is no churn. `--adopt-links` also adopts links that point into
`config/modules/` but do not match the current entry.

### adopt

`adopt <target>` takes over an existing target:

- A symlink under `config/modules/` is recorded as managed.
- A `copy`-mode entry copies the live file into the module source, making the
  live content the source of truth. The module source is overwritten; commit
  or back it up yourself if it had content you want to keep.

### unlink

Removes links that dcli owns. Without arguments it processes every managed
target. A target that is no longer a dcli-owned link is skipped and reported.
`--restore-backup` restores the newest backup for each removed target.
Directories created by `tree` mode are left in place.

### restore

`restore --list` shows backup ids. Backups are stored under
`state/hosts/<host>/dotfiles-backups/<UTC>/<sanitized-target-path>` with a
`manifest.yaml` next to them. Legacy sibling backups share the id `legacy`; pass
their target path instead.

`restore <id|target>` puts a backup payload back. If the target changed since
the backup (it is no longer a dcli-owned link or copy), restore refuses unless
`--force` is passed. Restored backups are removed from the state records; the
payload files remain on disk. If the target is still declared by an enabled
module, the next `apply` will manage it again.

### doctor

Checks managed links, copy fingerprints, backup payloads, and the manifest.
`--fix` recreates missing or wrong dcli links, drops stale backup records, and
leaves real paths alone (move those aside yourself).
`--import-legacy-backups` scans v1 state and sibling `*.backup.<timestamp>`
files and records them without moving them.

## State and migration

State lives at `state/hosts/<host>/dotfiles-state.yaml`.

Version 2 schema:

```yaml
version: 2
managed:
  - target: /home/user/.config/foo
    source: /home/user/.config/dcli/modules/foo/dotfiles/foo
    mode: link
    module: foo
    linked_at: "2026-01-01T00:00:00+00:00"
backups:
  - target: /home/user/.config/foo
    path: /home/user/.config/dcli/state/hosts/host/dotfiles-backups/20260101T000000Z-123/home/user/.config/foo
    module: foo
    reason: dotfile conflict
    created_at: "2026-01-01T00:00:00+00:00"
    legacy: false
```

Version 1 only had `backed_up`. On load, those records are migrated into
`backups` with `legacy: true`; the original sibling `*.backup.<timestamp>`
files are left in place and the paths are kept unchanged. Version 2 still
writes `backed_up` for one release so an older dcli can read state written by
this version.

Links created before version 2 are adopted on the next `apply` when their
module is still enabled. Links belonging to modules that were disabled before
the upgrade are not discoverable from state; inspect and remove those once by
hand if needed.

A backup is moved into the backup store with `rename`. Across filesystems
(EXDEV) dcli copies recursively, verifies the copy byte for byte, and only then
removes the original.

## Troubleshooting

### Never unlink these paths manually

If you remove a dcli link by hand, state still says the target is managed. The
next `apply` treats the missing target as drift and may restore the link; a
`restore` may then refuse because it cannot prove the target is dcli-owned.
Use `dcli dotfiles unlink <target>` and `dcli dotfiles restore` instead. If you
already removed something, run `dcli dotfiles doctor --fix` to reconcile.

### A link targets something unexpected

Run `dcli dotfiles diff` to see the expected source and the live link. If the
link is foreign, dcli reports a conflict; inspect it, then either remove it or
use `dcli dotfiles apply --force`.

### "target is outside HOME"

Targets are resolved through symlinked ancestors (for example, a symlinked
`~/.config`) and checked against the real `$HOME`. A target that escapes home
is rejected. Make the target resolve inside home or remove the symlink.

### "Overlapping targets"

One target is inside another. Nested targets are not supported because a
directory link would make the nested target resolve inside the module source
and create a self-referential link. Use `tree` mode for a directory, or pick
non-overlapping targets.

### Old sibling backups

They are intentionally left alone. Import them into the backup list with
`dcli dotfiles doctor --import-legacy-backups`, or delete them yourself once
the new backup is verified.
