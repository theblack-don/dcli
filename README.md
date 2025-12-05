# dcli

A declarative package management CLI tool for Arch Linux, inspired by NixOS. **Built with Rust for performance and reliability.**

## Features

- **Declarative Package Management**: Define your packages in YAML files and sync your system to match
- **Flatpak Support**: Seamlessly manage flatpak applications alongside pacman packages
- **Version Pinning (NixOS-Inspired)**: Pin packages to specific versions for reproducibility
- **Lockfile Generation**: Generate lockfiles like NixOS flake.lock to track exact package versions  
- **Smart System Updates**: `dcli update` respects version constraints automatically
- **Interactive Downgrades**: Safely downgrade packages with local cache and Arch Archive support
- **Module System**: Organize packages into reusable modules (gaming, development, etc.)
- **Host-Specific Configurations**: Maintain different package sets per machine
- **Automatic Backups**: Integrates with Timeshift/Snapper for automatic snapshots before changes (skip with `--no-backup`)
- **Conflict Detection**: Prevents enabling conflicting modules
- **Post-Install Hooks**: Run scripts after package installation (skip with `--no-hooks`)
- **Package Merge**: Import existing installed packages into your declarative config with `dcli merge`
- **Git Repository Management**: Built-in commands to sync configurations across machines
- **Self-Updating**: Update dcli itself with a single command
- **Package Management Shortcuts**: Quick wrappers around pacman and AUR helpers
- **Zero Runtime Dependencies**: Self-contained Rust binary with no external dependencies required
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
- `paru` or `yay` - AUR helper for AUR package support
- `timeshift` or `snapper` - For backup/snapshot functionality

**Note:** Unlike the Bash version, the Rust version has **no runtime dependencies**. No need for `go-yq`, `inetutils`, or any other tools - it's a self-contained binary!

### Upgrading from Bash Version

If you previously installed the bash-based version of dcli, you need to reinstall:

```bash
cd dcli
git pull
./install.sh
# Answer 'y' when prompted to reinstall
```

The new Rust version is a drop-in replacement with the same commands and configuration files. Your existing `~/.config/arch-config/` will continue to work without changes.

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

#### Option 1: Create Your Own Configuration

```bash
dcli init
```

This creates `~/.config/arch-config/` with:
- `config.yaml` - Main configuration (with your hostname auto-detected)
- `packages/base.yaml` - Base packages for all machines
- `packages/hosts/{hostname}.yaml` - Host-specific packages
- `packages/modules/` - Optional package modules (with examples)
- `scripts/` - Post-install hook scripts
- `state/` - Auto-generated state files (git-ignored)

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

## Usage

### Package Management Commands

### Version Pinning (NixOS-Inspired)

dcli supports NixOS-style version pinning for reproducible package management.

#### Pin Packages to Specific Versions

```bash
dcli pin vim 9.0.1234-1         # Pin to specific version
dcli pin firefox                # Pin to currently installed version
dcli unpin vim                  # Remove version constraint
```

#### Package Syntax with Version Constraints

Simple format (always latest):
```yaml
packages:
  - vim
  - git
  - firefox
```

Object format with version constraints:
```yaml
packages:
  - name: vim
    version: "9.0.1234-1"           # Exact version
  - name: git  
    version: ">=2.40.0-1"           # Minimum version
  - name: curl
    version: "<8.0.0-1"             # Maximum version
  - firefox                         # Mix with simple format
```

#### Generate Lockfile

Create a lockfile to track exact versions (like NixOS flake.lock):

```bash
dcli lock                           # Generates state/locked-versions.yaml
git add state/locked-versions.yaml
git commit -m "Lock package versions"
```

#### Check Version Status

```bash
dcli versions firefox               # Show installed, available, and cached versions
dcli outdated                       # Show packages not meeting constraints
```

#### Safe System Updates

`dcli update` automatically respects version constraints:

```bash
dcli update   # Updates all packages EXCEPT pinned ones
```

**Example:**
```
$ dcli update

Checking for version constraints...

The following packages have version constraints and will NOT be updated:
  • linux (6.6.1.arch1-1)
  • nvidia (545.29.06-1)

These packages are pinned. Use 'dcli unpin <package>' to allow updates.

Running system update (respecting version constraints)...
```

#### Constraint Behavior

| Constraint | Example | Update Behavior |
|-----------|---------|----------------|
| Exact | `version: "1.2.3-1"` | ❌ Excluded |
| Maximum | `version: "<2.0.0-1"` | ❌ Excluded |
| Minimum | `version: ">=1.0.0-1"` | ✅ Can update |
| None | Just package name | ✅ Updated normally |

#### Downgrades

When `dcli sync` detects packages need downgrading:

1. Shows packages with current → target versions
2. Prompts: select all, none, or specific packages
3. Attempts local cache first (`/var/cache/pacman/pkg/`)
4. Falls back to Arch Linux Archive
5. Skips if version unavailable

**Example workflow:**
```bash
# Pin critical packages
dcli pin linux 6.6.1.arch1-1
dcli pin nvidia 545.29.06-1

# Update safely - pinned packages stay at specified versions
dcli update

# Generate lockfile after testing
dcli lock
git add state/locked-versions.yaml
git commit -m "Lock working configuration"
```



```bash
dcli update                    # Update system (respects version constraints)
dcli update --no-backup        # Update system without Timeshift backup
dcli <package-name>            # Search for package
dcli install <package>         # Install package
dcli remove <package>          # Remove package
```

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

#### Enable/Disable Modules

```bash
dcli module list                # Show all modules and their status
dcli module enable gaming       # Enable gaming module
dcli module disable gaming      # Disable gaming module
```

#### Sync Packages

```bash
dcli sync                       # Preview and install missing packages
dcli sync --dry-run             # Show what would be installed/removed
dcli sync --prune               # Also remove packages not in config
dcli sync --force               # Skip confirmation prompts
dcli sync --no-backup           # Skip Timeshift backup
dcli sync --no-hooks            # Skip post-install hooks for enabled modules
dcli merge                      # Add unmanaged installed packages to host config
dcli merge --dry-run            # Preview packages that would be added
```

#### Check Status

```bash
dcli status                     # Show configuration and sync status
```

#### Merge Unmanaged Packages

The `merge` command helps you transition to declarative package management by adding currently installed packages that aren't in your configuration to your host-specific config file:

```bash
dcli merge                      # Add unmanaged packages to host config
dcli merge --dry-run            # Preview what would be added
```

This is useful when:
- Setting up dcli on an existing system with many installed packages
- You've installed packages manually and want to track them declaratively
- You want to ensure all installed packages are managed by dcli

**Example:**
```
$ dcli merge --dry-run
=== Merge Preview ===
The following packages would be added to your host config:

  • neovim
  • ripgrep
  • fzf
  • lazygit

Run 'dcli merge' to add these packages.
```

### Backup & Snapshot Commands

dcli supports both Timeshift and Snapper for system backups. The tool will auto-detect which one you have installed, or you can configure it in `config.yaml`:

```yaml
# Optional: specify backup tool (auto-detects if not set)
backup_tool: timeshift  # or "snapper"
```

**Backup Commands:**
```bash
dcli backup                     # Create snapshot
dcli backup list                # List snapshots
dcli backup check               # Check backup configuration
dcli backup delete <snapshot>   # Delete a snapshot
dcli restore                    # Restore snapshot (interactive)
dcli restore <snapshot>         # Restore specific snapshot
```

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

## Flatpak Support

dcli seamlessly integrates flatpak package management alongside traditional pacman/AUR packages.

### Setup

Ensure flatpak is installed and Flathub is configured:

```bash
sudo pacman -S flatpak
flatpak remote-add --if-not-exists --user flathub https://flathub.org/repo/flathub.flatpakrepo
```

### Configuration

Configure the installation scope in `~/.config/arch-config/config.yaml`:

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

### Version Pinning

Flatpak version pinning is not currently supported - flatpaks always install the latest available version. This feature may be added in future releases.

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

- Ddubs: https://gitlab.com/dwilliam62
- Tyler Kelly: https://gitlab.com/Zaney

Hope you enjoy!
