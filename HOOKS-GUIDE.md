# Module Hooks Guide

This guide explains how to use pre-install and post-install hooks in dcli modules.

## Overview

Modules can define two types of hooks:

- **Pre-install hooks**: Run **before** packages are installed
- **Post-install hooks**: Run **after** packages are installed

Both hooks support the same behavior modes and tracking system.

## Hook Behavior Modes

Hooks support four behavior modes:

| Mode | Description |
|------|-------------|
| `ask` (default) | Prompts the user before running the hook |
| `once` | Runs automatically the first time, then skips on subsequent syncs |
| `always` | Runs automatically every time `dcli sync` is executed |
| `skip` | Never runs the hook (useful for temporarily disabling) |

## Pre-Install Hooks

Pre-install hooks are perfect for system preparation tasks that must happen **before** package installation, such as:

- Enabling multilib repository for 32-bit support
- Adding custom repositories
- Installing prerequisite packages
- Modifying system configuration files

### Example: Steam Module with Multilib Support

Here's a complete example of a Steam module that enables multilib before installing Steam:

**Directory structure:**
```
modules/
└── gaming/
    ├── module.yaml
    ├── packages.yaml
    └── scripts/
        └── enable-multilib.sh
```

**modules/gaming/module.yaml:**
```yaml
description: Gaming packages and Steam support

# Pre-install hook to enable multilib (runs before packages install)
pre_install_hook: scripts/enable-multilib.sh

# Post-install hook to configure Steam (runs after packages install)
post_install_hook: scripts/setup-steam.sh

# Run pre-install hook only once (system preparation)
hook_behavior: once

conflicts: []
package_files:
  - packages.yaml
```

**modules/gaming/packages.yaml:**
```yaml
description: Gaming packages

packages:
  - steam
  - lib32-nvidia-utils  # Requires multilib
  - wine
  - lutris
```

**modules/gaming/scripts/enable-multilib.sh:**
```bash
#!/bin/bash
# Enable multilib repository in pacman.conf

set -e

echo "Enabling multilib repository..."

# Check if multilib is already enabled
if grep -q "^\[multilib\]" /etc/pacman.conf; then
    echo "✓ Multilib already enabled"
    exit 0
fi

# Backup pacman.conf
cp /etc/pacman.conf /etc/pacman.conf.backup

# Enable multilib by uncommenting the section
sed -i '/^#\[multilib\]/,/^#Include/ s/^#//' /etc/pacman.conf

# If that didn't work (section was commented differently), add it manually
if ! grep -q "^\[multilib\]" /etc/pacman.conf; then
    echo "" >> /etc/pacman.conf
    echo "[multilib]" >> /etc/pacman.conf
    echo "Include = /etc/pacman.d/mirrorlist" >> /etc/pacman.conf
fi

echo "✓ Multilib enabled in /etc/pacman.conf"

# Sync package databases
echo "Syncing package databases..."
pacman -Sy

echo "✓ Multilib repository is now active"
```

**modules/gaming/scripts/setup-steam.sh:**
```bash
#!/bin/bash
# Post-install configuration for Steam

set -e

echo "Configuring Steam..."

# Accept Steam license (if needed)
# Add any post-install setup here

echo "✓ Steam setup complete"
echo "You can now launch Steam from your applications menu"
```

### Using the Module

1. **Enable the module:**
   ```bash
   dcli module enable gaming
   ```

2. **Sync your system:**
   ```bash
   dcli sync
   ```

3. **What happens:**
   - dcli runs validation
   - Creates a backup (unless `--no-backup`)
   - **Pre-install hook runs**: Enables multilib repository
   - Installs packages: steam, lib32-nvidia-utils, wine, lutris
   - **Post-install hook runs**: Configures Steam
   - Updates state file

## Legacy Module Format

Pre-install hooks also work with legacy single-file modules:

**modules/gaming.yaml:**
```yaml
description: Gaming packages with Steam

packages:
  - steam
  - lib32-nvidia-utils
  - wine
  - lutris

conflicts: []

# Pre-install hook (path relative to arch-config root)
pre_install_hook: scripts/enable-multilib.sh

# Post-install hook
post_install_hook: scripts/setup-steam.sh

# Run hooks only once
hook_behavior: once
```

Place your scripts in `~/.config/arch-config/scripts/`:
```
~/.config/arch-config/
├── config.yaml
├── modules/
│   └── gaming.yaml
└── scripts/
    ├── enable-multilib.sh
    └── setup-steam.sh
```

## Hook Execution Order

During `dcli sync`, hooks execute in this order:

1. **Validation** - Checks configuration is valid
2. **Backup** - Creates system snapshot (unless `--no-backup`)
3. **Pre-install hooks** - Runs for all enabled modules
4. **Package installation** - Installs/removes packages
5. **Dotfiles sync** - Creates symlinks
6. **Post-install hooks** - Runs for all enabled modules
7. **State update** - Saves installed package list

## Skipping Hooks

You can skip all hooks during sync:

```bash
dcli sync --no-hooks
```

This skips both pre-install and post-install hooks.

## Hook Tracking

dcli tracks hook execution state in `state/hooks-executed.yaml`:

```yaml
hooks:
  - module: pre_gaming
    script: /home/user/.config/arch-config/modules/gaming/scripts/enable-multilib.sh
    script_hash: "1234567890"
    executed_at: "2025-01-15T10:30:00Z"
    status: executed
  - module: gaming
    script: /home/user/.config/arch-config/modules/gaming/scripts/setup-steam.sh
    script_hash: "9876543210"
    executed_at: "2025-01-15T10:35:00Z"
    status: executed
```

Note: Pre-install hooks are tracked with `pre_` prefix (e.g., `pre_gaming`).

### Hook States

- **Not Run**: Hook has never been executed
- **Executed**: Hook ran successfully (won't run again unless behavior is `always`)
- **Modified**: Script changed since last execution (will run again)
- **Skipped**: User marked to permanently skip

## Interactive Prompts

With `hook_behavior: ask`, dcli prompts before running:

```
Pre-install hook for module 'gaming'
  Script: /home/user/.config/arch-config/modules/gaming/scripts/enable-multilib.sh

Run this hook? [Y/n/s] (Y=yes, n=no this time, s=skip permanently):
```

Options:
- **Y** (default): Run the hook
- **n**: Skip this time (will ask again next sync)
- **s**: Mark as permanently skipped (won't ask again)

## Best Practices

1. **Use pre-install hooks for system preparation:**
   - Enabling repositories
   - Installing dependencies that other packages need
   - Modifying system configuration

2. **Use post-install hooks for application setup:**
   - User configuration
   - Service enabling
   - Initial application setup

3. **Choose appropriate behavior:**
   - `once` for one-time system setup (like enabling multilib)
   - `always` for configuration that should reapply every sync
   - `ask` when you want manual control

4. **Make scripts idempotent:**
   - Scripts should check if work is already done
   - Safe to run multiple times
   - Example: Check if multilib is enabled before enabling

5. **Use proper error handling:**
   - Set `set -e` to exit on errors
   - Provide clear output messages
   - Create backups before modifying system files

## Managing Hooks

### View Hook Status

```bash
dcli hooks status
```

Shows execution status of all hooks.

### Reset Hook State

```bash
dcli hooks reset gaming
```

Marks the hook as not executed, allowing it to run again.

### Run Hooks Manually

```bash
dcli hooks run
```

Opens TUI to select and run hooks manually.

## Common Use Cases

### 1. Enable Multilib (Pre-install)
For packages requiring 32-bit support

### 2. Add Custom Repository (Pre-install)
Before installing packages from that repository

### 3. Install Build Dependencies (Pre-install)
For AUR packages with specific build requirements

### 4. Enable Services (Post-install)
Start systemd services after package installation

### 5. Configure Applications (Post-install)
Set up user configurations, licenses, etc.

## Troubleshooting

### Hook Not Running

Check:
1. Hook path is correct (relative to module directory for directory modules)
2. Script has executable permissions: `chmod +x script.sh`
3. Hook isn't marked as skipped: `dcli hooks status`
4. Hook behavior isn't set to `skip`

### Hook Fails

- Check script output for errors
- Run manually with: `sudo bash /path/to/script.sh`
- Verify script has proper error handling
- Check system logs if modifying system files

### Reset Hook

If you need to run a `once` hook again:

```bash
dcli hooks reset gaming
```

Or edit `state/hooks-executed.yaml` manually (not recommended).
