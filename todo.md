# Multi-Package-Manager — Progress Tracker

## Status: 🔨 In Progress

---

## Phase 1: Config Layer (`src/config/mod.rs`)
- [x] Add `OverlayManagerType` enum (implemented as `ManagerName` enum with alias parsing)
- [x] Add per-distro package fields to `Config` (with serde aliases)
- [x] Add `enabled_managers` field to `Config`
- [x] Add `packages_flatpak` and `packages_nix` fields to `Config`
- [x] Add `packages_rpm` field to `Config`
- [x] Add `resolve_enabled_managers()` function
- [x] Add `is_manager_enabled()` helper
- [x] Update `Config::merge()` for new fields

## Phase 2: Package Resolution (`src/package/mod.rs`)
- [x] Update `get_declared_packages()` to include per-distro packages
- [x] Filter overlay packages by `enabled_managers`
- [x] Match native distro packages to detected package manager

## Phase 3: New `dcli managers` Command
- [x] Create `src/commands/managers.rs`
- [x] Register in `src/commands/mod.rs`
- [x] Add CLI enum + dispatch in `src/main.rs`

## Phase 4: Update `dcli status`
- [x] Show enabled managers section
- [x] Show per-manager package counts

## Phase 5: Update `dcli validate`
- [x] Validate `enabled_managers` entries
- [x] Warn on packages_* for disabled managers
- [x] Check overlay manager binaries

## Phase 6: Docs & Example
- [x] Update `example-services-config.yaml`

---

## Change Log

| Time | Action |
|---|---|
| 16:40 | Created plan.md and todo.md |
| — | Starting Phase 1... |
| — | Phases 1–6 implemented; managers/status/validate updated; example config extended |
