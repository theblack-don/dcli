# dcli

A declarative package management CLI tool for Arch Linux, inspired by NixOS.

## Features

- **Declarative Package Management**: Define your packages in JSON files and sync your system to match
- **Module System**: Organize packages into reusable modules (gaming, development, etc.)
- **Host-Specific Configurations**: Maintain different package sets per machine
- **Automatic Backups**: Integrates with Timeshift for automatic snapshots before changes
- **Conflict Detection**: Prevents enabling conflicting modules
- **Post-Install Hooks**: Run scripts after package installation (e.g., udev rules setup)
- **Package Management Shortcuts**: Quick wrappers around pacman and paru

## Installation

### Prerequisites

- Arch Linux or Arch-based distribution
- `jq` - Required for JSON parsing
- `paru` - AUR helper (optional, but recommended)
- `timeshift` - For backup functionality (optional)

### Install

```bash
git clone https://gitlab.com/theblackdon/dcli.git
cd dcli
./install.sh
```

The installer will:
1. Copy `dcli` to `/usr/local/bin/` (requires sudo)
2. Set executable permissions
3. Verify the installation
4. Check for dependencies

### Initialize Configuration

After installation, initialize your arch-config directory:

```bash
dcli init
```

This creates `~/.config/arch-config/` with:
- `config.json` - Main configuration (with your hostname auto-detected)
- `packages/base.json` - Base packages for all machines
- `packages/hosts/{hostname}.json` - Host-specific packages
- `packages/modules/` - Optional package modules
- `scripts/` - Post-install hook scripts
- `state/` - Auto-generated state files (git-ignored)

## Usage

### Package Management Commands

```bash
dcli update                    # Update system (paru -Syu --noconfirm)
dcli <package-name>            # Search for package
dcli install <package>         # Install package
dcli remove <package>          # Remove package
```

### Declarative Package Management

#### Define Base Packages

Edit `~/.config/arch-config/packages/base.json`:

```json
{
  "description": "Base packages for all machines",
  "packages": [
    "base",
    "linux",
    "linux-firmware",
    "networkmanager",
    "vim",
    "git",
    "jq",
    "htop",
    "tmux"
  ]
}
```

#### Define Host-Specific Packages

Edit `~/.config/arch-config/packages/hosts/{hostname}.json`:

```json
{
  "description": "Packages specific to my-laptop",
  "packages": [
    "tlp",
    "powertop",
    "laptop-mode-tools"
  ],
  "exclude": []
}
```

#### Create Modules

Create `~/.config/arch-config/packages/modules/gaming.json`:

```json
{
  "description": "Gaming packages and tools",
  "packages": [
    "steam",
    "lutris",
    "wine",
    "gamemode"
  ],
  "conflicts": [],
  "post_install_hook": ""
}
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
```

#### Check Status

```bash
dcli status                     # Show configuration and sync status
```

### Timeshift Backup Commands

```bash
dcli backup                     # Create snapshot
dcli backup list                # List snapshots
dcli restore                    # Restore snapshot (interactive)
dcli restore <snapshot>         # Restore specific snapshot
dcli -d <snapshot>              # Delete snapshot
dcli -c backup                  # Check snapshot integrity
```

## Module System

Modules allow you to organize packages by purpose and enable/disable them as needed.

### Module Structure

```json
{
  "description": "Module description",
  "packages": [
    "package1",
    "package2"
  ],
  "conflicts": ["other-module"],
  "post_install_hook": "scripts/my-setup.sh"
}
```

### Conflict Detection

If two modules conflict (e.g., different window managers), dcli will:
1. Detect the conflict when enabling
2. Prompt to disable the conflicting module
3. Prevent both from being enabled simultaneously

### Post-Install Hooks

Modules can specify scripts to run after package installation:

```json
{
  "description": "Controller support",
  "packages": ["xboxdrv", "steam-devices"],
  "post_install_hook": "scripts/install-controller-udev-rules.sh"
}
```

The hook script receives sudo privileges and runs from the arch-config directory.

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

The `state/installed.json` file is auto-generated and already git-ignored.

### Multiple Machines

Use the same arch-config repository across multiple machines:

1. Clone your arch-config repo to `~/.config/arch-config`
2. Update `config.json` to set the correct hostname
3. Create a host-specific file in `packages/hosts/{hostname}.json`
4. Run `dcli sync`

Or let `dcli init` create fresh configs and manually migrate your modules.

## Example Workflows

### Setting up a new gaming machine

```bash
# Install dcli
git clone https://gitlab.com/theblackdon/dcli.git
cd dcli
./install.sh

# Initialize configuration
dcli init

# Enable gaming modules
dcli module enable gaming
dcli module enable controller-support

# Add custom packages
cd ~/.config/arch-config
# Edit packages/base.json to add your preferred packages

# Sync system
dcli sync
```

### Maintaining multiple machines

```bash
# Create a git repo for your arch-config
cd ~/.config/arch-config
git init
git add .
git commit -m "Initial config"
git remote add origin git@gitlab.com:yourname/arch-config.git
git push -u origin main

# On second machine
dcli init  # Create initial structure
cd ~/.config/arch-config
rm -rf *  # Remove generated files
git clone git@gitlab.com:yourname/arch-config.git .
# Update config.json with this machine's hostname
# Create packages/hosts/{new-hostname}.json
dcli sync
```

## Troubleshooting

### dcli not found after installation

Try:
```bash
hash -r  # Refresh shell's command cache
```

Or restart your terminal.

### Sync fails with package conflicts

Use pacman to resolve conflicts manually:
```bash
sudo pacman -S <conflicting-package>
```

Then run `dcli sync` again.

### Missing jq dependency

```bash
sudo pacman -S jq
```

## Architecture

- **Base packages**: Installed on all machines (`packages/base.json`)
- **Host-specific packages**: Unique to each machine (`packages/hosts/{hostname}.json`)
- **Modules**: Optional package sets (`packages/modules/*.json`)
- **Additional packages**: Ad-hoc packages in `config.json`
- **Exclusions**: Host-specific package exclusions

Priority order:
1. Load base packages
2. Load host-specific packages (and exclusions)
3. Load enabled module packages
4. Load additional packages from config.json
5. Apply exclusions

## Contributing

Contributions welcome! Please open an issue or submit a pull request.

## License

MIT License - feel free to use and modify as needed.

## See Also

- [Example arch-config repository](https://gitlab.com/theblackdon/arch-config) - Reference configuration with modules for gaming, development, etc.
