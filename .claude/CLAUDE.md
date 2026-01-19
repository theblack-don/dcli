# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

**dcli** is a declarative package management tool for Arch Linux built in Rust. It brings NixOS-style configuration management to Arch, allowing users to define their entire system in YAML or Lua files.

## Build & Development Commands

### Building & Testing Workflow

**IMPORTANT**: After making code changes, always build AND install to the local installation so the user can test:

```bash
# Standard development workflow
cargo build                           # Build changes
cargo install --path . --force        # Install to ~/.cargo/bin/dcli for testing

# The user can now test with:
dcli <command>                        # Uses installed version at ~/.cargo/bin/dcli
```

**Never just build without installing.** The user needs the updated binary installed to test changes.

### Build Commands
```bash
cargo build                    # Debug build (for development)
cargo build --release          # Optimized release build (for production)
```

### Installation Commands
```bash
# Development installation (USE THIS for testing changes)
cargo install --path . --force        # Install to ~/.cargo/bin/dcli
                                      # --force overwrites existing installation

# Production installation
./install.sh                          # Install to /usr/local/bin (requires sudo)
```

### Testing
```bash
# After installing with cargo install --path . --force
dcli --help                    # Test installed version
dcli validate                  # Validate configuration
dcli module list               # Test module commands
dcli sync --dry-run           # Test sync without changes

# Direct testing (without installing)
./target/debug/dcli --help     # Test debug build directly
./target/release/dcli --help   # Test release build directly
```

## Architecture Overview

### Command Dispatch Pattern

All commands follow a consistent pattern:

1. **Entry point**: `src/main.rs` uses clap to parse CLI args and dispatch to command modules
2. **Command modules**: Each command in `src/commands/{command}.rs` implements business logic
3. **Config loading**: Commands use `ConfigPaths` to locate and load configuration
4. **State management**: Persistent state tracked in `~/.config/arch-config/state/`
5. **Error handling**: All commands return `Result<()>` with anyhow for error context

### Configuration System

The config system has several layers of complexity:

**Pointer vs Full Config:**
- `config.yaml` can be a "pointer" (just `host: hostname`) or a full config
- Pointer mode loads actual config from `hosts/{hostname}.yaml`
- Detection via `is_pointer_config_raw()` checking if only "host" field exists

**Import Resolution:**
- Configs can import other configs via `import:` list
- Circular import detection prevents infinite loops
- Imported lists extend main lists; main file scalar fields take precedence
- All imports must be within `~/.config/arch-config/` for security

**Module Format Auto-Detection:**
Three supported formats, auto-detected by `load_module()`:
1. **Legacy**: Single `module.yaml` file with packages and hooks
2. **Directory**: `module/` directory with `module.yaml` or `module.lua` + package files + scripts + optional dotfiles
3. **Lua**: Single `module.lua` file with dynamic configuration

Detection order: Directory > Lua > YAML (when multiple formats conflict)

### Package Management Flow

The sync operation is the core of dcli:

```
1. Load config & resolve paths
   ├── ConfigPaths from XDG dirs (~/.config/arch-config)
   └── Process imports recursively

2. Load declared packages
   ├── base.yaml (base system packages)
   ├── For each enabled_module: load_module()
   ├── Host file packages
   ├── system-packages-{host}.yaml (from merge)
   └── Apply exclusions

3. Query system state
   ├── pacman -Q (installed packages)
   └── flatpak list (installed flatpaks)

4. Create sync plan
   ├── to_install = declared - installed
   └── to_remove = installed - declared (if --prune)

5. Optional: Create system backup (timeshift/snapper)

6. Process modules (parallel or sequential)
   ├── [Parallel] Concurrent threads per module
   └── [Sequential] In-order with pre/post hooks per module

7. Install packages (via paru/yay for AUR)

8. Sync services (systemctl enable/disable)

9. Sync default apps (xdg-mime)

10. Create config backup (timestamped YAML snapshot)
```

**Key file**: `src/commands/sync.rs` (~500+ lines, contains main sync logic)

### Module System

Modules are the primary way to organize packages. Key concepts:

- **Module resolution**: `ModuleManager::resolve_module_path()` converts short names to full paths
- **Nesting support**: Modules can be in subdirectories (e.g., `window-managers/hyprland`)
- **Conflict detection**: Modules can declare `conflicts:` list to prevent incompatible modules
- **State tracking**: Hook execution tracked in `state/hooks-executed.yaml`
- **Processing modes**: 
  - Parallel (default): All modules processed concurrently, faster
  - Sequential: Ordered processing with per-module hooks, for dependency management

### Lua Integration

Lua provides dynamic configuration capabilities through a sandboxed environment:

**Architecture:**
```
Lua Script → Sandboxed mlua Environment → Helper Functions → Extract Config Table → Rust Structs
```

**11 Domain Modules** (in `src/lua/`):
- `hardware.rs` - CPU/GPU detection (has_nvidia, is_laptop, etc.)
- `system.rs` - System info (hostname, memory, kernel, etc.)
- `file.rs` - File operations (exists, read, read_lines)
- `env.rs` - Environment variables (home, user, config_dir)
- `package.rs` - Package queries (is_installed, version, etc.)
- `service.rs` - Service management
- `desktop.rs` - Desktop environment detection
- `power.rs` - Power profile management
- `security.rs` - Security tooling
- `util.rs` - Utility functions (contains, merge, version_compare)
- `log.rs` - Logging functions

**Usage in modules:**
```lua
-- modules/gpu-drivers.lua
local packages = {}

if dcli.hardware.has_nvidia() then
    table.insert(packages, "nvidia")
    table.insert(packages, "nvidia-utils")
elseif dcli.hardware.has_amd_gpu() then
    table.insert(packages, "mesa")
    table.insert(packages, "vulkan-radeon")
end

return {
    description = "GPU drivers (auto-detected)",
    packages = packages,
}
```

### State Management

Persistent state files in `~/.config/arch-config/state/`:

- `installed.yaml` - Declared packages (merged view)
- `hooks-executed.yaml` - Tracks which hooks have run (prevents re-execution)
- `services-state.yaml` - Enabled/disabled services state
- `defaults-state.yaml` - Current default app settings
- `config-backups/` - Timestamped configuration snapshots

**Pattern**: Load → Deserialize (serde) → Modify → Serialize → Write

### Progress Reporting

`DetailedProgress` struct provides clean text-based progress without spinners:

- **Timer thread**: Updates elapsed time every 500ms via background thread
- **Atomic control**: Uses `Arc<AtomicBool>` for thread-safe timer shutdown
- **Clean output**: ANSI escape codes for clearing lines (`\r\x1B[K`)
- **Per-package timing**: Shows time per package in sequential mode

**File**: `src/progress.rs`

### TUI Architecture

Interactive terminal UI powered by ratatui and crossterm:

**Event-driven architecture:**
```
Event Loop → (Key | Tick | Resize) → Screen Handler → UI Update → Render
```

**Screens** (in `src/tui/screens/`):
- Overview - System status and package summary
- Modules - Module management
- Packages - Package browser
- Sync - Sync operation with progress
- Settings - Configuration editor

**Components** (in `src/tui/components/`):
- Sidebar - Navigation
- Statusbar - Status messages
- Dialog - Confirmation dialogs

**File**: `src/tui/app.rs` (main application state)

## Important Conventions

### AUR Helper Resolution

Resolution order for AUR helper:
1. `config.aur_helper` (explicit in config)
2. Auto-detect: paru → yay
3. Bail with helpful error if none found

**Function**: `resolve_aur_helper()` in `src/config/mod.rs`

### Hook Behaviors

Hooks can have different behaviors controlled by `hook_behavior` (or `pre_hook_behavior`/`post_hook_behavior`):

- `ask` - Prompt before running (default)
- `always` - Run every sync without asking
- `once` - Run once, then mark as executed
- `skip` - Never run

**State tracking**: Prevents re-running hooks that shouldn't re-run

### Exclusion System

Users can exclude packages from modules:

```yaml
enabled_modules:
  - gaming

exclude:
  - steam    # Don't install steam from gaming module
```

Exclusions applied during package aggregation in `PackageManager::get_declared_packages()`

### Backup Strategy

**Config backups:**
- Automatic before sync (configurable with `config_backups.enabled`)
- Max count configurable (default 5, 0 = unlimited)
- Manual via `dcli save-config`

**System backups:**
- Timeshift or Snapper support
- Can backup on sync and/or update
- Configurable per operation via `system_backups.*` settings

## Key Files Reference

| File/Directory | Purpose | Lines |
|----------------|---------|-------|
| `src/main.rs` | CLI entry point, command dispatch | ~800 |
| `src/config/mod.rs` | Config loading, imports, validation | ~1600 |
| `src/commands/sync.rs` | Main sync logic | ~500 |
| `src/commands/module.rs` | Module enable/disable | ~300 |
| `src/commands/merge.rs` | Merge system packages to config | ~200 |
| `src/module/mod.rs` | Module discovery and management | ~300 |
| `src/package/mod.rs` | Package operations | ~200 |
| `src/lua/` | 11 Lua API modules | ~1000 total |
| `src/services.rs` | Systemd service management | ~200 |
| `src/defaults.rs` | Default apps (XDG MIME) | ~250 |
| `src/tui/` | Terminal UI framework | ~2000 total |
| `src/progress.rs` | Progress reporting | ~150 |
| `src/dotfiles.rs` | Dotfiles synchronization | ~300 |

## Common Tasks

### Adding a New Command

1. Create `src/commands/new_command.rs`
2. Implement `pub fn run(paths: &ConfigPaths, ...) -> Result<()>`
3. Add to `src/commands/mod.rs`: `pub mod new_command;`
4. Add enum variant to `Commands` in `src/main.rs`
5. Add match arm in `main()` to dispatch to your command
6. Add clap args/flags to the enum variant

### Adding a New Lua API Function

1. Add function to appropriate module in `src/lua/` (or create new module)
2. Register in `create_lua_environment()` in `src/lua/mod.rs`
3. Document in `docs/DCLI-LUA-API.md`
4. Update validation in `validate_lua_module_detailed()` if needed

### Adding State Tracking

1. Define struct with `serde::Serialize + Deserialize`
2. Create load/save functions (see `services.rs` for example)
3. Add state file to `.gitignore` in `state/` directory
4. Update relevant commands to load/modify/save state

### Modifying Config Schema

1. Update structs in `src/config/mod.rs` (with serde derives)
2. Update `load_config()` or related functions
3. Update validation in `src/commands/validate.rs`
4. Update documentation in `README.md` and relevant docs
5. Consider migration path for existing configs

## Module Format Details

### Directory-Based Modules

Directory modules support complex configurations:

```
modules/hyprland/
├── module.yaml              # Manifest (or module.lua)
├── packages.yaml            # Package lists
├── wayland-tools.yaml       # Additional package files
├── scripts/                 # Hooks
│   └── setup-hypr.sh
└── dotfiles/                # Auto-synced to ~/.config/
    ├── hypr/
    └── waybar/
```

**Key features:**
- `dotfiles_sync: true` auto-syncs `dotfiles/` dirs to `~/.config/`
- Explicit dotfiles via `dotfiles:` list for custom paths
- `package_files:` can reference multiple YAML package lists
- Hooks can be inline scripts or file references

### Dotfiles Management

Two modes for dotfiles in directory modules:

**Automatic sync:**
```yaml
# module.yaml
dotfiles_sync: true
# All directories in dotfiles/ → ~/.config/{dirname}
```

**Explicit mapping:**
```yaml
# module.yaml
dotfiles:
  - source: .zshrc
    target: ~/.zshrc
  - source: config/kitty
    target: ~/.config/kitty
```

**Conflict detection:** Errors if multiple modules target same path

## Validation

The validate command checks multiple layers:

1. **Schema validation** - Config loads without errors
2. **Module validation** - Hook paths exist, no package duplicates
3. **Lua validation** - Lua modules execute without errors
4. **Package validation** - Optional `--check-packages` queries package availability
5. **Conflict detection** - Modules don't conflict with each other
6. **Service validation** - Service unit files exist
7. **Defaults validation** - Desktop files exist for default apps

**File**: `src/commands/validate.rs`

## JSON Output

All commands support `--json` flag for machine-readable output. Pattern:

```rust
if json {
    println!("{}", serde_json::to_string_pretty(&output)?);
} else {
    // Human-readable colored output
}
```

## Error Handling

Uses `anyhow` for error propagation with context:

```rust
fs::read_to_string(&path)
    .with_context(|| format!("Failed to read config from {}", path.display()))?
```

Always provide helpful context about what operation failed.

## Documentation Files

The `docs/` folder contains user-facing documentation:

- `CHEAT-SHEET.md` - Quick reference for common commands
- `DCLI-LUA-API.md` - Complete Lua API reference
- `DIRECTORY-MODULES.md` - Directory module format guide
- `LUA-HOSTS.md` - Lua host configuration guide
- `LUA-MODULES.md` - Lua module creation guide
- `SERVICES.md` - Service management documentation

These docs are copied to user's arch-config during `dcli init`.
