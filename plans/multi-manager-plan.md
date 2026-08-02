# Multi-Package-Manager Support — Implementation Plan

## Overview

Add support for multiple package managers running simultaneously in dcli. Users can declare
per-distro package lists (`packages_arch`, `packages_debian`, `packages_fedora`) alongside
the universal `packages` list, and enable overlay managers (flatpak, nix) via `enabled_managers`.

## Design Decisions (from user Q&A)

| Decision | Choice |
|---|---|
| Relationship of `packages_*` to `packages` | **Additive** — `packages` is universal, `packages_*` are extras |
| What `enabled_managers` controls | **Additional** managers alongside the native one |
| `packages_rpm` meaning | **Local `.rpm` files** (like `deb_packages` for `.deb`) — separate from `packages_fedora` (DNF) |
| `packages_flatpak` / `packages_nix` | **New top-level fields**, coexist with `flatpak:` prefix syntax |
| `enabled_managers` gating | Manager **must appear** in `enabled_managers` for its `packages_*` to be used |
| Error handling | **Hard failure** — abort sync if any enabled manager fails |
| Aliases | `packages_arch` ↔ `packages_pacman`, `packages_debian` ↔ `packages_apt`, `packages_fedora` ↔ `packages_dnf` |
| Native manager in `enabled_managers` | Only required if `enabled_managers` is **explicitly set**; otherwise auto-detect |

## Config YAML Schema (After)

```yaml
host: my-machine

# Universal packages (always installed via native manager)
packages:
  - firefox
  - git

# Distro-specific extras (additive, only used on matching distro)
packages_arch:    # alias: packages_pacman
  - paru
  - pacman-contrib

packages_debian:  # alias: packages_apt
  - build-essential
  - apt-transport-https

packages_fedora:  # alias: packages_dnf
  - dnf-plugins-core
  - rpm-build

# Local .rpm file installs (like deb_packages for .deb)
packages_rpm:
  - ./my-app-1.0.rpm

# Overlay manager packages (require manager in enabled_managers)
packages_flatpak:
  - com.spotify.Client
  - org.signal.Signal

packages_nix:
  - nixpkgs#ripgrep
  - nixpkgs#fd

# Which additional managers are active alongside the native one
# If absent → auto-detect. If present → only listed managers are active.
# Aliases: "debian" ↔ "apt", "arch" ↔ "pacman", "fedora" ↔ "dnf"
enabled_managers:
  - flatpak
  - nix
```

## Implementation Phases

### Phase 1: Config Layer (`src/config/mod.rs`)
1. Add `OverlayManagerType` enum (Flatpak, Nix, Arch, Debian, Fedora, Rpm)
2. Add new fields to `Config` struct:
   - `packages_arch` / `packages_pacman` (serde alias)
   - `packages_debian` / `packages_apt` (serde alias)
   - `packages_fedora` / `packages_dnf` (serde alias)
   - `packages_rpm` (Vec<String> — local RPM files)
   - `packages_flatpak` (Vec<PackageEntry>)
   - `packages_nix` (Vec<PackageEntry>)
   - `enabled_managers` (Vec<String>)
3. Add `resolve_enabled_managers()` function
4. Add `is_manager_enabled()` helper
5. Update `Config::merge()` to merge new fields

### Phase 2: Package Resolution (`src/package/mod.rs`)
1. Update `get_declared_packages()` to include per-distro packages
2. Filter `packages_flatpak` / `packages_nix` based on `enabled_managers`
3. Only include `packages_arch` when native manager is pacman, etc.

### Phase 3: New `dcli managers` Command
1. Create `src/commands/managers.rs`
2. Register in `src/commands/mod.rs`
3. Add CLI enum variant in `src/main.rs`
4. Show: detected native manager, enabled overlay managers, package counts per manager

### Phase 4: Update `dcli status`
1. Show enabled_managers in status output
2. Show per-manager package counts

### Phase 5: Update `dcli validate`
1. Validate enabled_managers entries are recognized
2. Warn if packages_* lists exist for disabled managers
3. Check overlay manager binaries are installed

### Phase 6: Update Example Config
1. Update `example-services-config.yaml` with new fields

## File Change Summary

| File | Change Type |
|---|---|
| `src/config/mod.rs` | Major — new fields, enums, merge logic, resolution helpers |
| `src/package/mod.rs` | Moderate — filter packages by active manager |
| `src/commands/managers.rs` | **New file** |
| `src/commands/mod.rs` | Minor — add `pub mod managers` |
| `src/main.rs` | Minor — add `Managers` command variant |
| `src/commands/status.rs` | Moderate — show manager info |
| `src/commands/validate.rs` | Moderate — validate manager config |
| `example-services-config.yaml` | Minor — add example fields |
