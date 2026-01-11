use anyhow::{Context, Result};
use colored::*;
use std::fs;
use std::io::{self, Write};

use crate::config::ConfigPaths;

/// Initialize arch-config directory structure
pub fn run(paths: &ConfigPaths, bootstrap_blackdon: bool) -> Result<()> {
    if bootstrap_blackdon {
        return bootstrap_blackdon_config(paths);
    }

    println!("{}", "=== Initializing arch-config ===".blue());
    println!();

    // Check if already exists
    if paths.config_dir.exists() {
        println!("{}", "arch-config directory already exists".yellow());
        println!("Location: {}", paths.config_dir.display());
        print!("Reinitialize? [y/N] ");
        io::stdout().flush()?;

        let mut input = String::new();
        io::stdin().read_line(&mut input)?;

        if !input.trim().eq_ignore_ascii_case("y") {
            println!("{}", "Cancelled".yellow());
            return Ok(());
        }
    }

    // Create NEW directory structure (no packages/ parent directory)
    println!("{} Creating directory structure...", "→".blue());

    fs::create_dir_all(&paths.config_dir).context("Failed to create arch-config directory")?;

    // New structure: hosts/, modules/, scripts/, state/ at top level
    fs::create_dir_all(paths.config_dir.join("hosts"))
        .context("Failed to create hosts directory")?;

    fs::create_dir_all(paths.config_dir.join("modules"))
        .context("Failed to create modules directory")?;

    fs::create_dir_all(paths.config_dir.join("scripts"))
        .context("Failed to create scripts directory")?;

    fs::create_dir_all(&paths.state_dir).context("Failed to create state directory")?;

    println!("  {} {}", "✓".green(), paths.config_dir.display());
    println!("  {} {}/hosts", "✓".green(), paths.config_dir.display());
    println!("  {} {}/modules", "✓".green(), paths.config_dir.display());
    println!("  {} {}/scripts", "✓".green(), paths.config_dir.display());
    println!("  {} {}/state", "✓".green(), paths.config_dir.display());

    // Create .gitignore for state directory
    let state_gitignore = paths.state_dir.join(".gitignore");
    if !state_gitignore.exists() {
        println!("{} Creating state/.gitignore...", "→".blue());
        fs::write(&state_gitignore, "# Ignore all state files\n*\n")
            .context("Failed to create state/.gitignore")?;
        println!("  {} state/.gitignore", "✓".green());
    }

    // Create/update .gitignore for system-packages-*.yaml
    let root_gitignore = paths.config_dir.join(".gitignore");
    let gitignore_content = if root_gitignore.exists() {
        let existing = fs::read_to_string(&root_gitignore)?;
        if !existing.contains("system-packages") {
            format!(
                "{}\n# System packages merged from host (auto-generated, host-specific)\nsystem-packages-*.yaml\n",
                existing
            )
        } else {
            existing
        }
    } else {
        "# System packages merged from host (auto-generated, host-specific)\nsystem-packages-*.yaml\n".to_string()
    };

    if !root_gitignore.exists() || !fs::read_to_string(&root_gitignore)?.contains("system-packages")
    {
        println!("{} Updating .gitignore...", "→".blue());
        fs::write(&root_gitignore, gitignore_content)
            .context("Failed to create/update .gitignore")?;
        println!(
            "  {} .gitignore (added system-packages-*.yaml)",
            "✓".green()
        );
    }

    // Get hostname
    let hostname = hostname::get()
        .ok()
        .and_then(|h| h.into_string().ok())
        .unwrap_or_else(|| "localhost".to_string());

    // Get machine description
    print!("Describe this machine (e.g., 'Gaming Desktop', 'Work Laptop'): ");
    io::stdout().flush()?;
    let mut machine_desc = String::new();
    io::stdin().read_line(&mut machine_desc)?;
    let machine_desc = machine_desc.trim();
    let machine_desc = if machine_desc.is_empty() {
        format!("Configuration for {}", hostname)
    } else {
        machine_desc.to_string()
    };

    // Create config.yaml as POINTER file (new format)
    let config_file = paths.config_file.clone();
    if !config_file.exists() {
        println!("{} Creating config.yaml (pointer)...", "→".blue());

        let config_content = format!(
            r#"# dcli configuration pointer
# This file points to the active host configuration
# The full configuration lives in hosts/{}.yaml

# Active host
host: {}
"#,
            hostname, hostname
        );

        fs::write(&config_file, config_content).context("Failed to create config.yaml")?;
        println!("  {} config.yaml", "✓".green());
    } else {
        println!("  {} config.yaml already exists", "→".yellow());
    }

    // Create base.yaml in modules/ (new location)
    let base_file = paths.config_dir.join("modules/base.yaml");
    if !base_file.exists() {
        println!("{} Creating modules/base.yaml...", "→".blue());

        let base_content = r#"# Base packages installed on all systems
# These packages are included regardless of host or modules

description: Base system packages

packages:
  # Essential base system
  - base
  - base-devel

  # Kernel (uncomment the one you use)
  # - linux              # Standard kernel
  # - linux-zen          # Zen kernel (optimized for desktop)
  # - linux-lts          # Long-term support kernel
  # - linux-hardened     # Security-focused kernel

  # Firmware (usually needed)
  # - linux-firmware

  # Basic tools (uncomment as needed)
  # - git
  # - vim
  # - neovim
  # - htop

  # dcli dependencies
  - paru         # AUR helper (required for AUR package management)
  - fzf          # Fuzzy finder (required for dcli search/module/backup TUI)
  - timeshift    # System backup tool (required for dcli backup commands)
"#;

        fs::write(&base_file, base_content).context("Failed to create base.yaml")?;
        println!("  {} modules/base.yaml", "✓".green());
    } else {
        println!("  {} modules/base.yaml already exists", "→".yellow());
    }

    // Detect backup tool
    let backup_tool = detect_backup_tool();

    // Create host-specific FULL configuration file
    let host_file = paths.config_dir.join(format!("hosts/{}.yaml", hostname));
    if !host_file.exists() {
        println!("{} Creating host configuration...", "→".blue());

        let host_content = format!(
            r#"# Host configuration for {}
# {}

host: {}
description: {}

# Import shared configurations (optional)
# Example:
# import:
#   - hosts/shared/laptop-common.yaml

# Enabled modules
enabled_modules: []

# Module processing mode
# parallel: Collect and install all modules at once (faster, default)
# sequential: Process modules one-by-one in enabled_modules order (more control)
module_processing: parallel

# Host-specific packages
packages: []

# Exclude packages from base or modules
exclude: []

# Configuration backup settings
config_backups:
  enabled: true      # Auto-backup on sync
  max_backups: 5     # Keep last 5 backups (0 = unlimited)

# System backup settings
system_backups:
  enabled: true           # Global toggle for system backups
  backup_on_sync: true    # Create backup during dcli sync
  backup_on_update: true  # Create backup during dcli update
  tool: {}                # Backup tool: timeshift or snapper
  snapper_config: root    # Snapper config name (if using snapper)

# Update hooks (optional - run scripts before/after system updates)
# update_hooks:
#   pre_update: "scripts/pre-update.sh"   # Run before yay -Syu
#   post_update: "scripts/post-update.sh" # Run after flatpak update
#   behavior: ask                          # Options: ask, always, once, skip

# Settings
flatpak_scope: user
auto_prune: false

# AUR helper to use (auto-detects paru or yay if not specified)
# aur_helper: paru   # Options: paru, yay, or any AUR helper
"#,
            hostname, machine_desc, hostname, machine_desc, backup_tool
        );

        fs::write(&host_file, host_content).context("Failed to create host file")?;
        println!("  {} hosts/{}.yaml", "✓".green(), hostname);
    } else {
        println!("  {} hosts/{}.yaml already exists", "→".yellow(), hostname);
    }

    // Create example module
    let example_module = paths.config_dir.join("modules/example.yaml");
    if !example_module.exists() {
        println!("{} Creating example module...", "→".blue());

        let example_content = r#"# Example module template
# Copy this to create new modules, or delete it

description: Example module - customize or delete this

# List of packages in this module
packages: []

# Modules that conflict with this one
conflicts: []

# Script to run before installing packages (optional)
# Useful for system preparation like enabling multilib
pre_install_hook: ""

# Script to run after installing packages (optional)
post_install_hook: ""
"#;

        fs::write(&example_module, example_content).context("Failed to create example module")?;
        println!("  {} modules/example.yaml", "✓".green());
    }

    println!();
    println!("{}", "✓ arch-config initialized successfully!".green());
    println!();
    println!("{}", "Structure:".bold());
    println!("  config.yaml          → Points to hosts/{}.yaml", hostname);
    println!("  hosts/{}.yaml   → Your full configuration", hostname);
    println!("  modules/base.yaml    → Base packages for all hosts");
    println!("  modules/             → Optional package modules");
    println!("  scripts/             → Post-install hook scripts");
    println!();
    println!("Next steps:");
    println!("  1. Edit host config: hosts/{}.yaml", hostname);
    println!("  2. Edit base packages: modules/base.yaml");
    println!("  3. Run: dcli validate");
    println!("  4. Run: dcli module list");
    println!("  5. Run: dcli sync --dry-run");
    println!();
    println!("{}", "Advanced features:".bold());
    println!("  • Create shared configs in hosts/shared/");
    println!("  • Use 'import:' in host files to include shared configs");
    println!("  • Version control: dcli repo init");

    Ok(())
}

/// Bootstrap from BlackDon's config repository
fn bootstrap_blackdon_config(paths: &ConfigPaths) -> Result<()> {
    println!("{}", "=== Installing from BlackDon's Dotfiles ===".blue());
    println!();

    // Check if arch-config already exists
    if paths.config_dir.exists() {
        println!("{}", "arch-config directory already exists".yellow());
        print!("Do you want to backup and replace it? [y/N] ");
        io::stdout().flush()?;

        let mut input = String::new();
        io::stdin().read_line(&mut input)?;

        if !input.trim().eq_ignore_ascii_case("y") {
            println!("{}", "Cancelled".yellow());
            return Ok(());
        }

        // Backup existing directory
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let backup_dir = format!("{}.backup.{}", paths.config_dir.display(), timestamp);
        println!(
            "{} Backing up existing directory to: {}",
            "→".blue(),
            backup_dir
        );
        fs::rename(&paths.config_dir, &backup_dir)
            .context("Failed to backup existing directory")?;
    }

    // Create temporary directory for cloning
    let temp_dir = tempfile::tempdir().context("Failed to create temporary directory")?;
    let temp_path = temp_dir.path();

    println!(
        "{} Cloning BlackDon's arch-config from GitLab...",
        "→".blue()
    );

    // Clone the repository
    let clone_output = std::process::Command::new("git")
        .args(&["clone", "https://gitlab.com/theblackdon/arch-config"])
        .arg(temp_path)
        .output()
        .context("Failed to execute git clone")?;

    if !clone_output.status.success() {
        anyhow::bail!(
            "Failed to clone repository: {}",
            String::from_utf8_lossy(&clone_output.stderr)
        );
    }

    println!("{} Repository cloned successfully", "✓".green());

    // Create arch-config directory
    fs::create_dir_all(&paths.config_dir).context("Failed to create arch-config directory")?;

    // Copy all contents except .git, using NEW directory structure
    println!("{} Copying configuration files...", "→".blue());

    // NEW STRUCTURE: Copy modules/ directly to root level
    let modules_src = temp_path.join("modules");
    let packages_modules_src = temp_path.join("packages").join("modules");

    // Try new location first, fall back to old location
    if modules_src.exists() {
        let dest_modules = paths.config_dir.join("modules");
        copy_dir_recursive(&modules_src, &dest_modules)?;
        println!("  {} modules/", "✓".green());
    } else if packages_modules_src.exists() {
        let dest_modules = paths.config_dir.join("modules");
        copy_dir_recursive(&packages_modules_src, &dest_modules)?;
        println!("  {} modules/", "✓".green());
    } else {
        // Create empty modules directory if neither exists
        fs::create_dir_all(paths.config_dir.join("modules"))?;
        println!("  {} modules/ (empty)", "✓".green());
    }

    // NEW STRUCTURE: Create empty hosts/ directory (don't copy from repo)
    let hosts_dir = paths.config_dir.join("hosts");
    fs::create_dir_all(&hosts_dir).context("Failed to create hosts directory")?;
    println!("  {} hosts/", "✓".green());

    // Copy other directories
    for dir_name in &[
        "state",
        "scripts",
        "udev-rules",
        "dotfiles",
        "logos",
        "wallpapers",
    ] {
        let src_dir = temp_path.join(dir_name);
        if src_dir.exists() {
            let dest_dir = paths.config_dir.join(dir_name);
            copy_dir_recursive(&src_dir, &dest_dir)?;
        }
    }

    // Copy README if it exists
    let readme_src = temp_path.join("README.md");
    if readme_src.exists() {
        let readme_dest = paths.config_dir.join("README.md");
        fs::copy(&readme_src, &readme_dest).context("Failed to copy README.md")?;
    }

    println!("{} Configuration files copied", "✓".green());

    // Get current hostname
    let hostname = hostname::get()
        .ok()
        .and_then(|h| h.into_string().ok())
        .unwrap_or_else(|| "localhost".to_string());

    println!(
        "{} Creating config.yaml for host: {}",
        "→".blue(),
        hostname.green()
    );

    // Get machine description
    print!("Describe this machine (e.g., 'Gaming Desktop', 'Work Laptop'): ");
    io::stdout().flush()?;
    let mut machine_desc = String::new();
    io::stdin().read_line(&mut machine_desc)?;
    let machine_desc = machine_desc.trim();
    let machine_desc = if machine_desc.is_empty() {
        format!("Configuration for {}", hostname)
    } else {
        machine_desc.to_string()
    };

    // Create config.yaml as POINTER file (NEW format)
    let config_content = format!(
        r#"# dcli configuration pointer
# This file points to the active host configuration
# The full configuration lives in hosts/{}.yaml
# Bootstrapped from BlackDon's configuration

# Active host
host: {}
"#,
        hostname, hostname
    );

    fs::write(&paths.config_file, config_content).context("Failed to create config.yaml")?;
    println!("{} Created config.yaml (pointer)", "✓".green());

    // Create host-specific FULL configuration file (NEW format)
    println!("{} Creating host configuration...", "→".blue());

    let host_content = format!(
        r#"# Host configuration for {}
# {}
# Bootstrapped from BlackDon's configuration

host: {}
description: {}

# Import shared configurations (optional)
# Example:
# import:
#   - hosts/shared/laptop-common.yaml

# Enabled modules
enabled_modules: []

# Module processing mode
# parallel: Collect and install all modules at once (faster, default)
# sequential: Process modules one-by-one in enabled_modules order (more control)
module_processing: parallel

# Host-specific packages
packages: []

# Exclude packages from base or modules
exclude: []

# Configuration backup settings
config_backups:
  enabled: true      # Auto-backup on sync
  max_backups: 5     # Keep last 5 backups (0 = unlimited)

# System backup settings
system_backups:
  enabled: true           # Global toggle for system backups
  backup_on_sync: true    # Create backup during dcli sync
  backup_on_update: true  # Create backup during dcli update
  tool: timeshift         # Backup tool: timeshift or snapper
  snapper_config: root    # Snapper config name (if using snapper)

# Update hooks (optional - run scripts before/after system updates)
# update_hooks:
#   pre_update: "scripts/pre-update.sh"   # Run before yay -Syu
#   post_update: "scripts/post-update.sh" # Run after flatpak update
#   behavior: ask                          # Options: ask, always, once, skip

# Settings
flatpak_scope: user
auto_prune: false
"#,
        hostname, machine_desc, hostname, machine_desc
    );

    let host_file = paths.config_dir.join(format!("hosts/{}.yaml", hostname));
    fs::write(&host_file, host_content).context("Failed to create host file")?;
    println!("  {} hosts/{}.yaml", "✓".green(), hostname);

    println!();
    println!("{}", "=== Installation Complete! ===".green());
    println!();
    println!(
        "{}",
        "Successfully installed from BlackDon's dotfiles".green()
    );
    println!();
    println!("{}", "⚠️  IMPORTANT: Repository Ownership".yellow());
    println!("{}", "━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━".yellow());
    println!("• This configuration is now DISCONNECTED from BlackDon's repository");
    println!("• You CANNOT push changes back to BlackDon's repo (main branch is protected)");
    println!("• This is YOUR configuration now - customize it freely!");
    println!();
    println!("{}", "Structure:".bold());
    println!("  config.yaml          → Points to hosts/{}.yaml", hostname);
    println!("  hosts/{}.yaml   → Your full configuration", hostname);
    println!("  modules/             → Package modules from BlackDon");
    println!("  scripts/             → Post-install hook scripts");
    println!();
    println!("Next steps:");
    println!("  1. Edit host config: hosts/{}.yaml", hostname);
    println!("  2. Review modules: dcli module list");
    println!("  3. Enable modules: dcli module enable <module-name>");
    println!("  4. Validate config: dcli validate");
    println!("  5. Preview sync: dcli sync --dry-run");
    println!();
    println!("Optional:");
    println!("  • Initialize your own git repo: dcli repo init");

    Ok(())
}

/// Detect which backup tool is installed
fn detect_backup_tool() -> String {
    // Check for timeshift first (most common)
    if which::which("timeshift").is_ok() {
        println!(
            "  {} Detected backup tool: {}",
            "→".blue(),
            "timeshift".green()
        );
        return "timeshift".to_string();
    }

    // Check for snapper
    if which::which("snapper").is_ok() {
        println!(
            "  {} Detected backup tool: {}",
            "→".blue(),
            "snapper".green()
        );
        return "snapper".to_string();
    }

    // Default to timeshift if neither is found
    println!(
        "  {} No backup tool detected, defaulting to: {}",
        "→".yellow(),
        "timeshift".cyan()
    );
    println!("    Install with: sudo pacman -S timeshift");
    println!("    Or: sudo pacman -S snapper");
    "timeshift".to_string()
}

/// Recursively copy a directory
fn copy_dir_recursive(src: &std::path::Path, dst: &std::path::Path) -> Result<()> {
    fs::create_dir_all(dst)
        .with_context(|| format!("Failed to create directory: {}", dst.display()))?;

    for entry in
        fs::read_dir(src).with_context(|| format!("Failed to read directory: {}", src.display()))?
    {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());

        if file_type.is_dir() {
            // Skip .git directory
            if entry.file_name() == ".git" {
                continue;
            }
            copy_dir_recursive(&src_path, &dst_path)?;
        } else if file_type.is_symlink() {
            // Handle symlinks - read the link and recreate it
            match fs::read_link(&src_path) {
                Ok(link_target) => {
                    // Try to create the symlink, but don't fail if it errors
                    // (broken symlinks are common in dotfiles)
                    let _ = std::os::unix::fs::symlink(&link_target, &dst_path);
                }
                Err(_) => {
                    // Skip broken symlinks
                    continue;
                }
            }
        } else {
            // Regular file - copy it
            match fs::copy(&src_path, &dst_path) {
                Ok(_) => {}
                Err(e) => {
                    // Log warning but continue with other files
                    eprintln!("Warning: Failed to copy {}: {}", src_path.display(), e);
                }
            }
        }
    }

    Ok(())
}
