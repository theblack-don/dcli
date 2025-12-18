# dcli

A declarative package management CLI tool for Arch Linux, inspired by NixOS. **Built with Rust for performance and reliability.**

## Features

- **Interactive TUI Interface**: Beautiful fzf-powered interfaces for package search, module management, snapshots, and hooks
- **Declarative Package Management**: Define your packages in YAML files and sync your system to match
- **System Services Management**: Declaratively manage systemd services alongside packages (NEW!)
- **Flexible Configuration Structure**: Choose between simple single-file or advanced multi-machine setups with imports
- **Config Migration Tool**: Safely migrate from old structure to new clean layout with `dcli migrate`
- **Flatpak Support**: Seamlessly manage flatpak applications alongside pacman packages
- **Module System**: Organize packages into reusable modules (gaming, development, etc.)
- **Host-Specific Configurations**: Maintain different package sets per machine with full config imports
- **Automatic Backups**: Integrates with Timeshift/Snapper for automatic snapshots before changes (skip with `--no-backup`)
- **Conflict Detection**: Prevents enabling conflicting modules
- **Post-Install Hooks**: Run scripts after package installation (skip with `--no-hooks`)
- **Safe Package Merge**: Capture manually installed packages to separate file (explicit packages only, never dependencies)
- **Git Repository Management**: Built-in commands to sync configurations across machines
- **Self-Updating**: Update dcli itself with a single command
- **Package Management Shortcuts**: Quick wrappers around pacman and AUR helpers
- **Zero Runtime Dependencies**: Self-contained Rust binary with no external dependencies required

### ✨ Interactive TUI Features

dcli provides beautiful, intuitive TUI interfaces powered by `fzf` for common operations:

| Command | Description | Features |
|---------|-------------|----------|
| `dcli search` | Search and install packages | Multi-select, live preview, AUR support |
| `dcli module enable` | Enable modules interactively | Multi-select, YAML preview |
| `dcli module disable` | Disable modules interactively | Multi-select, YAML preview |
| `dcli restore` | Select snapshot to restore | Browse snapshots, works with Timeshift/Snapper |
| `dcli hooks run` | Run post-install hooks | Browse hooks, preview script paths |

All TUI interfaces feature:
- 🎨 Consistent blue borders with cyan labels
- ⌨️ TAB for multi-select (where applicable)
- 🔍 Real-time search/filtering
- 📄 Live preview panes
- ⚡ Keyboard-driven workflow

**Optional dependency:** Install `fzf` to enable TUI features: `sudo pacman -S fzf`
## Installation

> **⚠️ ALPHA SOFTWARE DISCLAIMER**
> 
> dcli is currently in alpha stage. While it has been tested extensively, use at your own risk. Always maintain backups of your system before performing major operations. The author is not responsible for any system issues, data loss, or problems that may arise from using this tool. By using dcli, you accept full responsibility for your system's state and any changes made to it.

### Prerequisites

**Required:**
- Arch Linux or Arch-based distribution
- **Rust toolchain (cargo)** - Only needed for building/updating, not for runtime
  - The install script will offer to install Rust automatically if not found
  - Or install manually: `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`

**Optional (recommended):**
- `paru` or `yay` - AUR helper for AUR package support (configurable via `aur_helper` setting)
- `timeshift` or `snapper` - For backup/snapshot functionality

**Note:** Unlike the Bash version, the Rust version has **no runtime dependencies**. No need for `go-yq`, `inetutils`, or any other tools - it's a self-contained binary!

### Install

```bash
git clone https://gitlab.com/theblackdon/dcli.git
cd dcli
./install.sh
```

The installer will:
1. Check for Rust and offer to install it automatically if not found
2. Build the Rust binary with `cargo build --release` (if not already built)
3. Copy the binary to `/usr/local/bin/dcli` (requires sudo)
4. Set executable permissions
5. Verify the installation
6. Check for optional dependencies (AUR helper, backup tools)

### Migrating from Bash Version to Rust Version

If you're currently using the bash version of dcli, upgrading to the Rust version is easy! **Your configuration files remain completely unchanged.**

#### Why Upgrade?

- **Zero Runtime Dependencies**: No need for `go-yq` or other external tools
- **Faster Performance**: Rust binary is significantly faster than bash scripts
- **Better Error Handling**: More robust error messages and handling
- **Improved Reliability**: Compiled binary with type safety
- **Same Configuration**: All your YAML configs work exactly the same!

#### Quick Migration (Recommended)

Simply run the automated migration script:

```bash
cd ~/dcli  # or wherever you cloned dcli
git pull origin main
./update-to-rust.sh
```

That's it! The script will:
- Back up your current bash version
- Install Rust toolchain (if needed)
- Build the Rust binary
- Replace the old bash script
- Verify everything works
- Preserve all your configuration files

#### What Changes?

**Nothing in your workflow!** All commands work exactly the same:
- ✅ `dcli sync` - Same behavior
- ✅ `dcli module enable/disable` - Same behavior  
- ✅ `dcli backup` - Same behavior
- ✅ Your YAML configuration files - Unchanged
- ✅ Your modules and hooks - Unchanged

The only difference is improved performance and no external dependencies!

#### Rollback (if needed)

If you need to go back to the bash version:

```bash
sudo cp /usr/local/bin/dcli.bash.backup /usr/local/bin/dcli
```

### Initialize Configuration

After installation, you have two options to initialize your arch-config:

#### Option 1: Create Your Own Configuration (New Structure)

```bash
dcli init
```

This creates `~/.config/arch-config/` with the **new clean structure**:
```
arch-config/
├── config.yaml           # Pointer to active host config
├── hosts/
│   └── {hostname}.yaml   # Full host configuration
├── modules/
│   ├── base.yaml         # Base packages for all machines
│   └── example.yaml      # Example module template
├── scripts/              # Post-install hook scripts
└── state/                # Auto-generated state files (git-ignored)
```

**New Structure Benefits:**
- Cleaner organization (no `packages/` parent directory)
- Host files contain full configuration (not just packages)
- Support for config imports across machines
- Easier multi-machine management

**Backwards Compatible:** Existing configs with `packages/` structure still work!

#### Option 2: Bootstrap from BlackDon's Configuration

Want to start with a pre-configured setup? Use the bootstrap option:

```bash
dcli init -b
# or
dcli init --bd
```

This will:
- Clone BlackDon's arch-config from GitLab
- Copy all packages, modules, and scripts
- Create a fresh `config.yaml` with your hostname
- Create a new host-specific configuration file
- **Disconnect from BlackDon's repository** (you start fresh!)

**Important:** After bootstrapping, the configuration is completely yours. You cannot push changes back to BlackDon's repository. To version control your customizations, run `dcli repo init` and create your own repository.

Perfect for users who want to:
- Get started quickly with a battle-tested configuration
- Use BlackDon's curated package modules
- Have a solid foundation to customize from

## Configuration Structure

dcli supports two directory structures. New installations use the clean structure, while existing installations continue to work.

### New Structure (Recommended)

```
arch-config/
├── config.yaml              # Pointer file (just contains: host: hostname)
├── hosts/
│   ├── laptop.yaml         # Full config for laptop
│   ├── desktop.yaml        # Full config for desktop
│   └── shared/             # Optional: shared configs
│       └── common.yaml
├── modules/
│   ├── base.yaml           # Base packages (auto-loaded)
│   ├── gaming/             # Module directory
│   │   ├── module.yaml
│   │   └── packages.yaml
│   └── dev.yaml            # Simple module file
├── scripts/                # Post-install hooks
├── system-packages.yaml    # Auto-generated by 'dcli merge' (git-ignored)
└── state/                  # Runtime state (git-ignored)
```

### Host Configuration Files

Host files now contain your complete configuration:

```yaml
# hosts/laptop.yaml
host: laptop
description: Work Laptop

# Import shared configurations (optional)
import:
  - hosts/shared/common.yaml

# Enabled modules
enabled_modules:
  - gaming
  - dev-tools

# Host-specific packages
packages:
  - tlp
  - laptop-mode-tools

# Exclude packages from base or modules
exclude:
  - steam  # Don't want gaming on work laptop

# Settings
flatpak_scope: user
auto_prune: false
backup_tool: timeshift

# AUR helper (auto-detects paru or yay if not specified)
aur_helper: paru  # Options: paru, yay, or any compatible AUR helper
```

### Config Import Feature

Share configurations across multiple machines:

```yaml
# hosts/laptop.yaml
import:
  - hosts/shared/laptop-common.yaml

# hosts/desktop.yaml
import:
  - hosts/shared/desktop-common.yaml
  - hosts/shared/gaming-common.yaml
```

This allows you to:
- Create shared configs for similar machines
- Avoid duplication across hosts
- Organize complex configurations
- Import multiple files recursively

### AUR Helper Configuration

dcli supports declarative AUR helper configuration, allowing you to specify which AUR helper to use for package management.

**Supported AUR Helpers:**
- `paru` (recommended)
- `yay`
- Any compatible AUR helper that supports pacman-like syntax

**Configuration:**

Add the `aur_helper` field to your host configuration file:

```yaml
# hosts/laptop.yaml
host: laptop

# Specify which AUR helper to use
aur_helper: paru  # or 'yay'

# ... rest of your configuration
```

**Auto-Detection:**

If you don't specify an `aur_helper`, dcli will automatically detect which AUR helper is installed:
1. First checks for `paru`
2. Falls back to `yay` if paru is not found
3. Returns an error if neither is installed

**Changing Your AUR Helper:**

To switch from one AUR helper to another:

1. Install the new AUR helper (if not already installed):
   ```bash
   # To switch to paru
   sudo pacman -S paru

   # To switch to yay
   sudo pacman -S yay
   ```

2. Update your host configuration:
   ```bash
   dcli edit  # Opens your host config in your editor
   ```

3. Add or modify the `aur_helper` line:
   ```yaml
   aur_helper: paru  # Change to your preferred helper
   ```

4. Save and close the file. The new AUR helper will be used immediately for all package operations.

**Which commands use the AUR helper?**

All package management commands respect the `aur_helper` configuration:
- `dcli sync` - Installs/updates packages
- `dcli install <package>` - Installs packages (including AUR packages)
- `dcli remove <package>` - Removes packages
- `dcli update` - System updates
- `dcli search` - Interactive package search

### Old Structure (Still Supported)

```
arch-config/
├── config.yaml              # Full config with all settings
├── packages/
│   ├── base.yaml
│   ├── hosts/
│   │   └── hostname.yaml
│   └── modules/
│       └── gaming.yaml
└── scripts/
```

**No migration required!** Your existing configuration continues to work.

### Migration Command

Optionally migrate to the new structure:

```bash
dcli migrate --dry-run  # Preview changes
dcli migrate            # Perform migration (creates backup)
```

The migration:
- Moves `packages/modules/` → `modules/`
- Moves `packages/hosts/` → `hosts/`
- Moves `packages/base.yaml` → `modules/base.yaml`
- Converts `config.yaml` to pointer format
- Creates full host configuration file
- Preserves all modules, packages, and settings

## Usage

### Package Management Commands

```bash
dcli search                    # Interactive package search with fzf (TUI)
dcli install <package>         # Install package and add to config
dcli remove <package>          # Remove package
dcli update                    # Update system
dcli update --no-backup        # Update system without backup
dcli find <package>            # Find where a package is defined in your arch-config
```

#### Interactive Package Search

The `dcli search` command provides a beautiful TUI interface powered by fzf:

```bash
dcli search
```

**Features:**
- 🔍 Search through all available packages (official repos + AUR)
- 📦 Live preview showing package details
- ✨ Multi-select with TAB key
- 🎨 Blue border with cyan title
- ⚡ Automatically installs selected packages using `dcli install`

**Example workflow:**
1. Run `dcli search`
2. Type to filter packages (e.g., "firefox", "steam", "neovim")
3. Press TAB to select multiple packages
4. Press ENTER to install all selected packages
5. Each package is added to your host configuration automatically

**Requirements:** `fzf` and an AUR helper (`paru` or `yay`) must be installed

### Finding Packages in Your Config

As your arch-config grows, it can be hard to remember where you defined a package. Use the `find` command to locate it:

```bash
dcli find vim                  # Find where 'vim' is defined
dcli find firefox --json       # JSON output for scripting
```

**Example output:**
```
$ dcli find steam

✓ Found 'steam' in 1 location(s):

  → Module: gaming
    File: /home/user/.config/arch-config/packages/modules/gaming.yaml
```

The find command searches through:
- Base packages (`packages/base.yaml`)
- Host-specific packages (`packages/hosts/{hostname}.yaml`)
- All enabled modules
- Additional packages in `config.yaml`

### Declarative Package Management

#### Define Base Packages

Edit `~/.config/arch-config/packages/base.yaml`:

```yaml
# Base packages for all machines
description: Base packages for all machines

packages:
  - base
  - linux
  - linux-firmware
  - networkmanager
  - vim
  - git
  - go-yq
  - htop
  - tmux
```

#### Define Host-Specific Packages

Edit `~/.config/arch-config/packages/hosts/{hostname}.yaml`:

```yaml
# Packages specific to this machine
description: Packages specific to my-laptop

packages:
  - tlp
  - powertop
  - laptop-mode-tools

exclude: []
```

#### Create Modules

Create `~/.config/arch-config/packages/modules/gaming.yaml`:

```yaml
# Gaming packages and tools
description: Gaming packages and tools

packages:
  - steam
  - lutris
  - wine
  - gamemode

conflicts: []
post_install_hook: ""
```

#### System Services Management

Declaratively manage systemd services alongside your packages.

**Bootstrap from your current system:**
```bash
dcli merge --services           # Add currently enabled services to config
dcli merge --services --dry-run # Preview services that would be added
```

Or manually add a `services` section to your config or host file:

```yaml
# In config.yaml or hosts/{hostname}.yaml
services:
  enabled:
    - bluetooth      # Enable and start Bluetooth
    - sshd           # Enable and start SSH daemon
    - docker         # Enable and start Docker

  disabled:
    - cups           # Disable and stop printing service
    - NetworkManager-wait-online  # Disable wait-online service
```

When you run `dcli sync`, services will be automatically:
- **Enabled** and **started** if in the `enabled` list
- **Stopped** and **disabled** if in the `disabled` list

**Example output:**
```bash
$ dcli sync

Syncing services...
  ✓ Enabled sshd
  ✓ Started sshd
  ✓ Stopped cups
  ✓ Disabled cups

Services enabled: 1
Services disabled: 1
```

Services state is tracked in `~/.config/arch-config/state/services-state.yaml` and is automatically included in configuration backups.

**Note:** The `merge --services` command automatically filters out system-critical services (systemd, dbus, getty, display managers, etc.) to ensure you only manage user-space services.

**See [SERVICES.md](SERVICES.md) for detailed documentation.**

#### Enable/Disable Modules

```bash
dcli module list                # Show all modules and their status
dcli module enable              # Interactive module selection (TUI)
dcli module enable gaming       # Enable specific module
dcli module disable             # Interactive module selection (TUI)
dcli module disable gaming      # Disable specific module
```

**Interactive Module Selection:**

When you run `dcli module enable` or `dcli module disable` without specifying a module name, dcli launches an interactive TUI powered by fzf:

```bash
dcli module enable   # Select modules to enable
dcli module disable  # Select modules to disable
```

**Features:**
- 📋 Browse all available/enabled modules
- 📄 Live preview showing module YAML contents
- ✨ Multi-select with TAB key
- 🎨 Blue border with cyan title
- 🔍 Type to filter modules by name

**Example workflow:**
1. Run `dcli module enable`
2. Browse through available modules
3. Press TAB to select multiple modules (e.g., "gaming", "development")
4. View module details in the preview pane
5. Press ENTER to enable all selected modules

**Requirements:** `fzf` must be installed

#### Sync Packages

```bash
dcli sync                       # Preview and install missing packages
dcli sync --dry-run             # Show what would be installed/removed
dcli sync --prune               # Also remove packages not in config
dcli sync --force               # Skip confirmation prompts
dcli sync --no-backup           # Skip Timeshift backup
dcli sync --no-hooks            # Skip post-install hooks for enabled modules
dcli merge                      # Add unmanaged installed packages to system-packages.yaml
dcli merge --dry-run            # Preview packages that would be added
dcli merge --services           # Add currently enabled services to host config
dcli merge --services --dry-run # Preview services that would be added
```

#### Check Status

```bash
dcli status                     # Show configuration and sync status
```

#### Merge Unmanaged Packages and Services

The `merge` command helps you bootstrap your configuration from your current system:

**Packages:**
```bash
dcli merge                      # Add unmanaged packages to system-packages.yaml
dcli merge --dry-run            # Preview what would be added
```

**Services:**
```bash
dcli merge --services           # Add enabled services to host config
dcli merge --services --dry-run # Preview services that would be added
```

**What it does (packages):**
- Scans for explicitly installed packages (not dependencies)
- Excludes packages already in your config
- Creates/updates `system-packages.yaml` in arch-config root
- File is automatically loaded during `dcli sync`
- Packages are sorted alphabetically

**What it does (services):**
- Scans all enabled services on your system
- Filters out system-critical services (systemd, dbus, getty, display managers)
- Excludes services already in your config
- Adds services to your host configuration file
- Services are sorted alphabetically

**Safety Features:**
- Only captures explicit installs (uses `pacman -Qeq`)
- Filters system-critical services automatically
- Never includes dependencies
- Separate from your declarative config (packages)
- Clear warning about system responsibility
- Git-ignored by default (system-packages.yaml)

**Example:**
```
$ dcli merge --dry-run
=== Unmanaged Packages ===

These are packages you installed manually (not dependencies):

  • firefox
  • vim
  • htop
  • neovim
  • ripgrep
  • fzf
  • lazygit

[DRY RUN - No changes will be made]

These 42 packages would be added to:
  /home/user/.config/arch-config/system-packages.yaml

What is system-packages.yaml?
  • Auto-loaded during 'dcli sync' (like base.yaml)
  • Separate from your declarative config
  • Safe - only contains explicit packages (no dependencies)
  • You can gradually move packages to modules/host files
```

**Workflow:**
1. Install packages manually: `paru -S something`
2. Run `dcli merge` to capture them
3. Packages automatically sync with `dcli sync`
4. Gradually move packages to proper modules/host files
5. Re-run `dcli merge` to keep it updated

**⚠️ Important:** Review the package list carefully. You are responsible for managing your system. The dcli author is not responsible for any system issues.

### Configuration Backup & Restore

dcli provides a powerful backup and restore system specifically for your arch-config configuration. This is separate from system-level backups (Timeshift/Snapper) and focuses on protecting your dcli configuration files.

**Why use config backups?**
- 🛡️ Safety net when experimenting with modules and packages
- 🔄 Easy rollback to previous working configurations
- 💾 Keeps last N backups automatically (configurable)
- ✅ Validation before backup (won't backup broken configs)
- 🔗 Automatic dotfile re-symlinking after restore

**Configuration Backup Commands:**
```bash
dcli save-config                # Create a manual backup of your current config
dcli restore-config             # Interactive restore with fzf (select by date/time)
dcli restore-config <backup>    # Restore specific backup by name
```

**Setup (in your host YAML file):**

Add these settings to `~/.config/arch-config/hosts/{hostname}.yaml`:

```yaml
# Configuration backup settings
config_backups:
  enabled: true      # Auto-backup on dcli sync
  max_backups: 5     # Keep last 5 backups (0 = unlimited)
```

**Note:** New installations created with `dcli init` automatically include these settings with sensible defaults!

**What gets backed up:**
- Your active host configuration file
- All modules (entire `modules/` directory)
- All scripts (entire `scripts/` directory)
- All dotfiles configurations
- State directory (package state, hooks, dotfile mappings)
- `config.yaml` pointer file

**What doesn't get backed up:**
- Other host files (only backs up YOUR host)
- The `config-backups/` directory itself (prevents recursion)

**Backup Storage:**
- Location: `~/.config/arch-config/state/config-backups/`
- Format: Compressed tar.gz archives with separate JSON metadata
- Naming: `{hostname}-{timestamp}.tar.gz`

**Features:**

1. **Full Validation Before Backup**
   - Runs complete `dcli validate` check
   - Won't create backup if config has errors
   - Shows detailed validation output
   - Inspired by NixOS rebuild behavior

2. **Automatic Backup Rotation**
   - Keeps last N backups (configurable)
   - Automatically deletes oldest when limit reached
   - Set `max_backups: 0` for unlimited backups

3. **Auto-Backup on Sync**
   - Creates backup before `dcli sync` (if enabled)
   - Provides safety net before package changes
   - Can be disabled with `--no-backup` flag
   - Falls back to Timeshift/Snapper if config backups disabled

4. **Interactive Restore with fzf**
   - Browse backups by date and time
   - See backup type (manual, auto-sync, pre-restore)
   - View number of modules and packages
   - Beautiful TUI with live preview

5. **Safe Restore Process**
   - Creates pre-restore backup automatically
   - Restores complete configuration state
   - Re-symlinks all dotfiles after restore
   - Prompts to run `dcli sync` to apply changes

**Example Workflow:**

```bash
# Make changes to your config
vim ~/.config/arch-config/hosts/desktop.yaml
dcli module enable gaming

# Create a manual backup
dcli save-config

# Later: Experiment with changes
dcli module enable experimental-stuff
dcli sync

# Oops, something broke! Restore previous config
dcli restore-config
# [Interactive selection appears - choose the backup before experimental-stuff]

# Config is restored, dotfiles re-symlinked
# Now sync to apply the restored package configuration
dcli sync
```

**Backup Metadata Example:**

Each backup includes rich metadata in JSON format:

```json
{
  "timestamp": "2025-12-12T14:30:22Z",
  "timestamp_display": "2025-12-12 14:30",
  "hostname": "desktop",
  "active_host_file": "desktop.yaml",
  "enabled_modules": ["base", "gaming", "development"],
  "backup_type": "manual",
  "dcli_version": "0.1.0",
  "package_count": 342,
  "validation_passed": true
}
```

**Backup Types:**
- `manual` - Created with `dcli save-config`
- `auto-sync` - Created automatically during `dcli sync`
- `pre-restore` - Created before restoring another backup

**Tips:**
- Use `dcli save-config` before major changes
- Set `max_backups` based on your needs (5 is a good default)
- Backups are compressed (~1MB typical size)
- Backups are stored in git-ignored `state/` directory
- You can manually inspect backups: `tar -tzf backup.tar.gz`

### System Backup & Snapshot Commands

dcli also supports system-level backups using Timeshift and Snapper. The tool will auto-detect which one you have installed, or you can configure it in `~/.config/arch-config/"yourhostname".yaml`:

```yaml
# Optional: specify backup tool (auto-detects if not set)
backup_tool: timeshift  # or "snapper"
```

**System Backup Commands:**
```bash
dcli backup                     # Create system snapshot
dcli backup list                # List system snapshots
dcli backup check               # Check backup configuration
dcli backup delete <snapshot>   # Delete a system snapshot
dcli restore                    # Interactive system snapshot selection (TUI)
dcli restore <snapshot>         # Restore specific system snapshot
```

**Interactive Snapshot Selection:**

When you run `dcli restore` without specifying a snapshot, dcli launches an interactive TUI:

```bash
dcli restore
```

**Features:**
- 📸 Browse all available system snapshots
- 📅 See snapshot dates and descriptions
- 🎨 Blue border with cyan title
- ⚡ Works with both Timeshift and Snapper

**Example:**
1. Run `dcli restore`
2. Browse snapshots with arrow keys
3. Press ENTER to select and restore

**Requirements:** `fzf` must be installed

**Timeshift Example:**
```
$ dcli backup
→ Creating timeshift snapshot...
✓ Snapshot created successfully
```

**Snapper Example:**
```
$ dcli backup
→ Creating snapper snapshot...
✓ Snapshot created successfully

$ dcli backup list
→ Snapper config: root
# | Type   | Pre # | Date                     | Description
0 | single |       | 2025-12-02 10:30:00      | dcli backup (manual)
```

### Self-Update

Keep dcli up to date with the latest features and bug fixes:

```bash
dcli self-update
```

This will:
- Auto-detect your dcli git repository location (or prompt you)
- Pull the latest changes from git
- **Build the Rust binary** with `cargo build --release`
- Install the updated binary to `/usr/local/bin/dcli`
- Show you what changed between versions

**Example:**
```
$ dcli self-update
→ Found dcli repository at: /home/user/dcli
Current version: a1b2c3d
→ Pulling latest changes from git...
→ Building Rust binary with cargo...
✓ Build completed successfully
→ Installing updated dcli to /usr/local/bin...
✓ Update Complete!

Changes: a1b2c3d → e4f5g6h

To see what changed, run:
  cd /home/user/dcli && git log --oneline a1b2c3d..e4f5g6h
```

**Note:** The self-update command requires the Rust toolchain (cargo) to rebuild the binary. This is only needed when updating - normal usage requires no dependencies!

## Module System

Modules allow you to organize packages by purpose and enable/disable them as needed.

### Module Structure

```yaml
# Module description
description: Module description

# List of packages
packages:
  - package1
  - package2

# Conflicting modules
conflicts:
  - other-module

# Optional post-install script
post_install_hook: scripts/my-setup.sh
```

### Conflict Detection

If two modules conflict (e.g., different window managers), dcli will:
1. Detect the conflict when enabling
2. Prompt to disable the conflicting module
3. Prevent both from being enabled simultaneously

### Post-Install Hooks

Modules can specify scripts to run after package installation:

```yaml
# Module description
description: Module description

# List of packages
packages:
  - package1
  - package2

# Conflicting modules
conflicts:
  - other-module

# Optional post-install script
post_install_hook: scripts/my-setup.sh
```

The hook script receives sudo privileges and runs from the arch-config directory.

**Hook Execution Tracking**: Post-install hooks are tracked with SHA256 hashes to ensure they run only once. If you modify a hook script, it will automatically re-run on the next sync. This prevents unnecessary re-execution while ensuring updates are applied.

## Hook Management

dcli provides comprehensive control over when and how post-install hooks execute, giving you fine-grained control through both interactive prompts and declarative configuration.

### Interactive Hook Prompts

During `dcli sync`, you'll be prompted before running each post-install hook:

```
Post-install hook for module 'gaming'
  Script: /home/user/.config/arch-config/scripts/setup-gaming.sh

Run this hook? [Y/n/s] (Y=yes, n=no this time, s=skip permanently):
```

**Response options:**
- **Y** or Enter: Run the hook this time (default)
- **n**: Skip this time, but ask again on next sync
- **s**: Skip permanently - mark as "don't run" in state file

This is especially useful when:
- Reconfiguring modules that have already been set up
- Testing changes without running potentially destructive scripts
- You want to manually run a hook later

### Hook Management Commands

```bash
dcli hooks list                 # Show all hooks and their status
dcli hooks skip <module>        # Mark a hook as permanently skipped
dcli hooks reset <module>       # Reset hook to "not run" state
dcli hooks run                  # Interactive hook selection (TUI)
dcli hooks run <module>         # Manually run a specific module's hook
```

**Interactive Hook Selection:**

When you run `dcli hooks run` without specifying a module, dcli launches an interactive TUI:

```bash
dcli hooks run
```

**Features:**
- 🔧 Browse all modules with post-install hooks
- 📄 Live preview showing hook script path
- 🎨 Blue border with cyan title
- ⚡ Automatically runs selected hook with confirmation

**Example:**
1. Run `dcli hooks run`
2. Browse modules with arrow keys
3. Preview shows the hook script location
4. Press ENTER to select and run

**Requirements:** `fzf` must be installed

**Example workflow:**
```bash
# List all hooks and their status
$ dcli hooks list
=== Post-Install Hooks Status ===

✓ Executed gaming
  Script: /home/user/.config/arch-config/scripts/setup-gaming.sh
  Last run: 2025-12-02T10:30:00+00:00

○ Not Run development
  Script: /home/user/.config/arch-config/scripts/install-dev-tools.sh

⊘ Skipped window-managers/hyprland
  Script: /home/user/.config/arch-config/scripts/install-hypr-dotfiles.sh

# Skip a hook permanently
$ dcli hooks skip gaming
✓ Marked hook for module 'gaming' as skipped - will not run during sync

# Reset a hook to run on next sync
$ dcli hooks reset gaming
✓ Reset hook for module 'gaming' - will run on next sync

# Manually run a hook with confirmation
$ dcli hooks run development
Post-install hook for module 'development'
  Script: /home/user/.config/arch-config/scripts/install-dev-tools.sh

Run this hook? [Y/n]:
```

### Declarative Hook Behavior

Control hook execution declaratively in your module YAML files with the `hook_behavior` field:

```yaml
description: Gaming packages and setup

packages:
  - steam
  - lutris
  - gamemode

post_install_hook: scripts/setup-gaming.sh
hook_behavior: ask  # Controls when/how the hook runs
```

**Available behaviors:**

| Behavior | Description | Use Case |
|----------|-------------|----------|
| `ask` | Prompt user before running (default) | Most hooks - gives user control |
| `always` | Always run, no questions asked | Idempotent scripts that should run every sync |
| `once` | Run once without prompting | Initial setup scripts |
| `skip` | Never run this hook | Deprecated or optional hooks |

**Examples:**

```yaml
# Example 1: Always-run hook for keeping dotfiles in sync
description: Hyprland window manager

packages:
  - hyprland
  - waybar

post_install_hook: scripts/sync-hypr-dotfiles.sh
hook_behavior: always  # Run every sync to keep dotfiles updated
```

```yaml
# Example 2: One-time setup hook
description: Development environment

packages:
  - neovim
  - rust
  - nodejs

post_install_hook: scripts/setup-dev-environment.sh
hook_behavior: once  # Only runs once, automatically marks as complete
```

```yaml
# Example 3: Disabled hook (kept for reference)
description: Legacy module

packages:
  - some-package

post_install_hook: scripts/old-setup.sh
hook_behavior: skip  # Hook is disabled, won't run
```

### Hook State Tracking

Hooks are tracked in `~/.config/arch-config/state/hooks-executed.yaml`:

```yaml
hooks:
- module: gaming
  status: executed
  script_hash: '12345678901234567890'
  executed_at: 2025-12-02T10:30:00+00:00
- module: development
  status: not_run
- module: window-managers/hyprland
  status: skipped
```

**Status values:**
- `executed`: Hook has been run successfully
- `not_run`: Hook has never been run
- `skipped`: Hook is permanently skipped

**Automatic re-execution:** If you modify a hook script, dcli detects the change via hash comparison and automatically re-runs it on the next sync.

### Hook Behavior Priority

When determining whether to run a hook, dcli uses this priority order:

1. **YAML `hook_behavior: always`** → Always runs, overrides everything
2. **YAML `hook_behavior: skip`** → Never runs (unless overridden by `always`)
3. **State file `status: skipped`** → Don't run (set by `dcli hooks skip`)
4. **YAML `hook_behavior: once`** → Run once without asking
5. **YAML `hook_behavior: ask`** (default) → Prompt the user
6. **Modified script** → Always prompts, even if previously executed

### Best Practices

**For module authors:**
- Use `hook_behavior: ask` (default) for most hooks - gives users control
- Use `hook_behavior: always` only for truly idempotent scripts
- Use `hook_behavior: once` for initial setup that shouldn't repeat
- Write idempotent hooks when possible (safe to run multiple times)

**For users:**
- Use `dcli hooks list` to see what will run before syncing
- Use `dcli hooks skip` to disable hooks you don't need
- Use `dcli hooks reset` to re-run hooks after manual changes
- Review hook scripts before running with `Y` during prompts

**Example idempotent hook:**
```bash
#!/bin/bash
# scripts/setup-gaming.sh - Safe to run multiple times

# Create directories if they don't exist
mkdir -p ~/.config/steam
mkdir -p ~/.local/share/lutris

# Copy config only if different
if ! diff -q gaming.conf ~/.config/steam/gaming.conf &>/dev/null; then
    cp gaming.conf ~/.config/steam/gaming.conf
    echo "Updated Steam configuration"
fi

# Enable systemd service if not already enabled
if ! systemctl --user is-enabled gamemode &>/dev/null; then
    systemctl --user enable --now gamemode
    echo "Enabled gamemode service"
fi
```

## Flatpak Support

dcli seamlessly integrates flatpak package management alongside traditional pacman/AUR packages.

### Setup

Ensure flatpak is installed and Flathub is configured:

```bash
sudo pacman -S flatpak
flatpak remote-add --if-not-exists --user flathub https://flathub.org/repo/flathub.flatpakrepo
```

### Configuration

Configure the installation scope in `~/.config/arch-config/hosts/"yourhostname".yaml`:

```yaml
# Flatpak installation scope: "user" (default) or "system"
flatpak_scope: user
```

- **`user`**: Flatpaks installed per-user in `~/.local/share/flatpak/` (default, no sudo required)
- **`system`**: Flatpaks installed system-wide in `/var/lib/flatpak/` (requires sudo)

### Package Declaration

Flatpaks can be declared in modules or config.yaml using two formats:

#### Prefix Format (Simple)

```yaml
packages:
  - steam                           # Regular pacman package
  - flatpak:com.spotify.Client     # Flatpak using prefix
  - flatpak:com.obsproject.Studio  # Another flatpak
  - discord                         # Regular pacman package
```

#### Object Format (Explicit)

```yaml
packages:
  - steam                           # Regular pacman package
  - name: com.spotify.Client        # Flatpak using object format
    type: flatpak
  - name: org.videolan.VLC
    type: flatpak
  - discord                         # Regular pacman package
```

Both formats work identically - choose whichever you prefer!

### Example Module with Flatpaks

Create `~/.config/arch-config/packages/modules/media.yaml`:

```yaml
description: Media applications (mix of pacman and flatpak)

packages:
  # Native packages
  - mpv
  - ffmpeg
  
  # Flatpak applications
  - flatpak:com.spotify.Client
  - flatpak:org.videolan.VLC
  - name: org.kde.kdenlive
    type: flatpak
  
  # More native packages
  - audacity

conflicts: []
post_install_hook: ""
```

### Sync Behavior

Flatpaks integrate seamlessly with `dcli sync`:

```bash
dcli sync                  # Install missing flatpaks and pacman packages
dcli sync --dry-run        # Preview flatpak and pacman changes
dcli sync --prune          # Remove unmanaged flatpaks AND pacman packages
```

**Example sync output:**
```
=== Sync Summary ===
Packages to install: 3
Flatpaks to install: 2

Packages to install:
  steam
  discord
  htop

Flatpaks to install:
  com.spotify.Client
  org.videolan.VLC
```

### State Tracking

Flatpaks are tracked in `state/installed.yaml` with their type and version:

```yaml
packages:
  - name: steam
    version: "1.0.0.79-1"
    type: pacman
  - name: com.spotify.Client
    version: "1.2.63.394.g126b0d89"
    type: flatpak
  - name: org.videolan.VLC
    version: "3.0.21"
    type: flatpak
```

### Finding Flatpak Package Names

Visit [Flathub](https://flathub.org/) to browse applications. The package name is the **Application ID** (e.g., `com.spotify.Client`).

Or search from the command line:
```bash
flatpak search spotify
```

### Troubleshooting Flatpaks

**Flatpaks not appearing in application menu:**
- Logout and login again to refresh XDG_DATA_DIRS
- Or restart your desktop environment

**Installation fails with "No remote refs found":**
```bash
flatpak remote-add --if-not-exists --user flathub https://flathub.org/repo/flathub.flatpakrepo
```

**Check installed flatpaks:**
```bash
flatpak list --user        # User-installed flatpaks
flatpak list --system      # System-installed flatpaks
```

## Repository Management

dcli includes built-in git commands to make managing your configuration across multiple computers easy - no git knowledge required!

### First Computer Setup

After running `dcli init`, set up version control:

```bash
dcli repo init
```

This will:
- Walk you through creating a GitHub/GitLab repository
- Configure git with your credentials
- Push your config to the remote repository
- All with helpful prompts and error handling!

**Example flow:**
```
$ dcli repo init
Version control your arch-config? [Y/n] y
Platform? [1] GitHub [2] GitLab: 1
Repository URL: https://github.com/username/my-arch-config.git
Git username: username
Git email: user@example.com

→ Initializing git repository...
→ Configuring git user...
→ Pushing to remote...
✓ Repository set up successfully!
```

### Additional Computer Setup

On your second (or third, fourth...) computer:

```bash
# After installing dcli
dcli repo clone
```

This will:
- Clone your arch-config repository  
- Auto-detect the current hostname
- Create a host-specific configuration file
- Commit and push the new host config

**Example:**
```
$ dcli repo clone
Repository URL: https://github.com/username/my-arch-config.git

→ Cloning repository...
→ Configuring for: laptop
→ Creating host-specific config...
✓ arch-config cloned successfully!

Run 'dcli sync' to install packages
```

### Syncing Changes

**Push your changes:**
```bash
dcli repo push
```

Commits and pushes your local changes to the remote repository.

**Pull updates from other machines:**
```bash
dcli repo pull
```

Pulls changes made on other computers.

**Check status:**
```bash
dcli repo status
```

Shows git status and remote information.

### Multi-Machine Workflow

**Scenario: Add a new module on your desktop, use it on your laptop**

On desktop:
```bash
# Create and enable a new module
vim ~/.config/arch-config/packages/modules/development.yaml
dcli module enable development
dcli sync

# Push changes
dcli repo push
```

On laptop:
```bash
# Pull the changes
dcli repo pull

# Enable the module and install
dcli module enable development
dcli sync
```

### Repository Structure

Your repository will look like this:

```
my-arch-config/
├── .gitignore              # config.yaml is auto-ignored
├── packages/
│   ├── base.yaml          # Shared across all machines
│   ├── modules/           # Shared modules
│   │   ├── gaming.yaml
│   │   ├── development.yaml
│   │   └── ...
│   └── hosts/             # Machine-specific configs
│       ├── desktop.yaml   # Your desktop config
│       └── laptop.yaml    # Your laptop config  
├── scripts/               # Shared scripts
└── udev-rules/           # Shared udev rules
```

Each machine maintains its own `config.yaml` (git-ignored) with the correct hostname and enabled modules.

### Troubleshooting

**Authentication fails during push/pull:**

For HTTPS:
- Use a Personal Access Token instead of password
- GitHub: https://docs.github.com/en/authentication
- GitLab: https://docs.gitlab.com/ee/user/profile/personal_access_tokens.html

For SSH:
- Ensure your SSH key is added to GitHub/GitLab
- Test: `ssh -T git@github.com`

**Merge conflicts:**
```bash
cd ~/.config/arch-config
git status  # See conflicted files
# Edit files to resolve conflicts
git add .
git commit
dcli repo push
```


## Advanced Usage

### Environment Variables

- `ARCH_CONFIG_DIR` - Override the default config location (`~/.config/arch-config`)

```bash
ARCH_CONFIG_DIR=/custom/path dcli sync
```

### Git Integration

Track your configuration with git:

```bash
cd ~/.config/arch-config
git init
git add .
git commit -m "Initial arch-config"
git remote add origin <your-git-repo>
git push -u origin main
```

The `state/installed.yaml` file is auto-generated and already git-ignored.

### Multiple Machines

Use the same arch-config repository across multiple machines:

1. Clone your arch-config repo to `~/.config/arch-config`
2. Update `config.yaml` to set the correct hostname
3. Create a host-specific file in `packages/hosts/{hostname}.yaml`
4. Run `dcli sync`

Or let `dcli init` create fresh configs and manually migrate your modules.

## Example Workflows

### Setting up a new gaming machine (with BlackDon's config)

```bash
# Install dcli
git clone https://gitlab.com/theblackdon/dcli.git
cd dcli
./install.sh

# Bootstrap from BlackDon's pre-configured setup
dcli init -b
# or: dcli init --bd

# Enable gaming modules (already created in BlackDon's config!)
dcli module list                # See all available modules
dcli module enable gaming
dcli module enable controller-support

# Sync system
dcli sync

# Optional: Version control your customizations
dcli repo init
```

### Setting up a media workstation with flatpaks

```bash
# Install dcli
git clone https://gitlab.com/theblackdon/dcli.git
cd dcli
./install.sh

# Initialize and set up flatpak
dcli init
sudo pacman -S flatpak
flatpak remote-add --if-not-exists --user flathub https://flathub.org/repo/flathub.flatpakrepo

# Create a media module with flatpak apps
cat > ~/.config/arch-config/packages/modules/media-production.yaml << 'EOF'
description: Media production tools

packages:
  # Native packages
  - ffmpeg
  - audacity
  - gimp
  
  # Flatpak applications (better sandboxing and updates)
  - flatpak:com.obsproject.Studio          # OBS Studio
  - flatpak:org.kde.kdenlive                # Video editor
  - flatpak:com.spotify.Client              # Music streaming
  - name: org.blender.Blender               # 3D modeling
    type: flatpak

conflicts: []
post_install_hook: ""
EOF

# Enable and sync
dcli module enable media-production
dcli sync
```

### Setting up a new machine (from scratch)

```bash
# Install dcli
git clone https://gitlab.com/theblackdon/dcli.git
cd dcli
./install.sh

# Initialize configuration from scratch
dcli init

# Add custom packages
cd ~/.config/arch-config
# Edit packages/base.yaml to add your preferred packages

# Create and enable modules
dcli module enable <your-module>

# Sync system
dcli sync
```

### Maintaining multiple machines

```bash
# First machine: Create a git repo for your arch-config
cd ~/.config/arch-config
git init
git add .
git commit -m "Initial config"
git remote add origin git@gitlab.com:yourname/arch-config.git
git push -u origin main

# Or use the built-in command:
dcli repo init

# On second machine: Use dcli's built-in clone command
dcli repo clone
# This automatically handles hostname detection and host file creation!

# Or manually:
dcli init  # Create initial structure
cd ~/.config/arch-config
rm -rf *  # Remove generated files
git clone git@gitlab.com:yourname/arch-config.git .
# Update config.yaml with this machine's hostname
# Create packages/hosts/{new-hostname}.yaml
dcli sync
```

## Troubleshooting

### "hostname: command not found" error

If you see this error when running `dcli init` or `dcli repo clone`, you're running the old bash-based version of dcli. To fix:

```bash
cd dcli
git pull
./install.sh
# Answer 'y' when prompted to reinstall
```

The new Rust version doesn't require the `hostname` command and has no runtime dependencies.

### dcli not found after installation

Try:
```bash
hash -r  # Refresh shell's command cache
```

Or restart your terminal.

### "cargo (Rust toolchain) not found" error

The install script will offer to install Rust automatically. If you prefer to install manually:

```bash
# Option 1: Install with rustup (recommended)
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source $HOME/.cargo/env
./install.sh

# Option 2: Install from Arch repos
sudo pacman -S rust
./install.sh
```

**Note:** If you just installed Rust, you may need to reload your shell environment:
```bash
source $HOME/.cargo/env
```

### Build fails during installation

If the build fails even with Rust installed, make sure cargo is in your PATH:
```bash
source $HOME/.cargo/env
./install.sh
```

You can also try cleaning the build cache:
```bash
cargo clean
./install.sh
```

### Sync fails with package conflicts

Use pacman to resolve conflicts manually:
```bash
sudo pacman -S <conflicting-package>
```

Then run `dcli sync` again.

### Self-update fails to build

Ensure cargo is in your PATH:
```bash
source $HOME/.cargo/env
dcli self-update
```

### Backup commands fail

Install either timeshift or snapper:
```bash
# For Timeshift
sudo pacman -S timeshift

# For Snapper
sudo pacman -S snapper
```

## Architecture

- **Base packages**: Installed on all machines (`packages/base.yaml`)
- **Host-specific packages**: Unique to each machine (`packages/hosts/{hostname}.yaml`)
- **Modules**: Optional package sets (`packages/modules/*.yaml`)
- **Additional packages**: Ad-hoc packages in `config.yaml`
- **Exclusions**: Host-specific package exclusions

Priority order:
1. Load base packages
2. Load host-specific packages (and exclusions)
3. Load enabled module packages
4. Load additional packages from config.yaml
5. Apply exclusions

## Contributing

Contributions welcome! Please open an issue or submit a pull request.

## License

MIT License - feel free to use and modify as needed.

## See Also

- [Example arch-config repository](https://gitlab.com/theblackdon/arch-config) - Reference configuration with modules for gaming, development, etc.

## Special Recognitions

Thank you for all your assistance:

- Alice Alysia: https://gitlab.com/alicealysia
- Ddubs: https://gitlab.com/dwilliam62
- Tyler Kelly: https://gitlab.com/Zaney

Hope you enjoy!
