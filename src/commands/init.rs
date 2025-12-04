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

    // Create directory structure
    println!("{} Creating directory structure...", "→".blue());

    fs::create_dir_all(&paths.config_dir).context("Failed to create arch-config directory")?;

    fs::create_dir_all(&paths.packages_dir).context("Failed to create packages directory")?;

    fs::create_dir_all(paths.packages_dir.join("hosts"))
        .context("Failed to create packages/hosts directory")?;

    fs::create_dir_all(&paths.modules_dir())
        .context("Failed to create packages/modules directory")?;

    fs::create_dir_all(&paths.state_dir).context("Failed to create state directory")?;

    println!("  {} {}", "✓".green(), paths.config_dir.display());
    println!("  {} {}/packages", "✓".green(), paths.config_dir.display());
    println!(
        "  {} {}/packages/hosts",
        "✓".green(),
        paths.config_dir.display()
    );
    println!(
        "  {} {}/packages/modules",
        "✓".green(),
        paths.config_dir.display()
    );
    println!("  {} {}/state", "✓".green(), paths.config_dir.display());

    // Create .gitignore for state directory
    let state_gitignore = paths.state_dir.join(".gitignore");
    if !state_gitignore.exists() {
        println!("{} Creating state/.gitignore...", "→".blue());
        fs::write(&state_gitignore, "# Ignore all state files\n*\n")
            .context("Failed to create state/.gitignore")?;
        println!("  {} state/.gitignore", "✓".green());
    }

    // Get hostname
    let hostname = hostname::get()
        .ok()
        .and_then(|h| h.into_string().ok())
        .unwrap_or_else(|| "localhost".to_string());

    // Create config.yaml if it doesn't exist
    let config_file = paths.config_file.clone();
    if !config_file.exists() {
        println!("{} Creating config.yaml...", "→".blue());

        let config_content = format!(
            r#"# Main configuration for dcli declarative package management
# Edit this file to customize your system configuration

# Hostname of this machine
host: {}

# List of enabled modules
# Enable modules with: dcli module enable <module-name>
enabled_modules: []

# Additional packages not in any module
additional_packages: []

# Automatically remove unmanaged packages during sync
auto_prune: false

# Flatpak installation scope: "user" (default) or "system"
flatpak_scope: user
"#,
            hostname
        );

        fs::write(&config_file, config_content).context("Failed to create config.yaml")?;
        println!("  {} config.yaml", "✓".green());
    } else {
        println!("  {} config.yaml already exists", "→".yellow());
    }

    // Create base.yaml if it doesn't exist
    let base_file = paths.base_packages_file();
    if !base_file.exists() {
        println!("{} Creating packages/base.yaml...", "→".blue());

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
"#;

        fs::write(&base_file, base_content).context("Failed to create base.yaml")?;
        println!("  {} packages/base.yaml", "✓".green());
    } else {
        println!("  {} packages/base.yaml already exists", "→".yellow());
    }

    // Create host-specific file
    let host_file = paths.host_packages_file(&hostname);
    if !host_file.exists() {
        println!("{} Creating host-specific configuration...", "→".blue());

        print!("Describe this machine (e.g., 'Gaming Desktop'): ");
        io::stdout().flush()?;
        let mut machine_desc = String::new();
        io::stdin().read_line(&mut machine_desc)?;
        let machine_desc = machine_desc.trim();
        let machine_desc = if machine_desc.is_empty() {
            hostname.clone()
        } else {
            machine_desc.to_string()
        };

        let host_content = format!(
            r#"# Host-specific packages for {}
# {}

description: Packages specific to {}

# Packages to install only on this host
packages: []

# Packages to exclude from base or modules on this host
exclude: []
"#,
            hostname, machine_desc, hostname
        );

        fs::write(&host_file, host_content).context("Failed to create host file")?;
        println!("  {} packages/hosts/{}.yaml", "✓".green(), hostname);
    } else {
        println!(
            "  {} packages/hosts/{}.yaml already exists",
            "→".yellow(),
            hostname
        );
    }

    // Create example module
    let example_module = paths.modules_dir().join("example.yaml");
    if !example_module.exists() {
        println!("{} Creating example module...", "→".blue());

        let example_content = r#"# Example module template
# Copy this to create new modules, or delete it

description: Example module - customize or delete this

# List of packages in this module
packages: []

# Modules that conflict with this one
conflicts: []

# Script to run after installing packages (optional)
post_install_hook: ""
"#;

        fs::write(&example_module, example_content).context("Failed to create example module")?;
        println!("  {} packages/modules/example.yaml", "✓".green());
    }

    println!();
    println!("{}", "✓ arch-config initialized successfully!".green());
    println!();
    println!("Next steps:");
    println!("  1. Edit: {}", config_file.display());
    println!("  2. Edit: {}", base_file.display());
    println!("  3. Run: dcli validate");
    println!("  4. Run: dcli module list");
    println!("  5. Run: dcli sync --dry-run");
    println!();
    println!("Optional:");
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

    // Copy all contents except .git and packages/hosts/
    println!("{} Copying configuration files...", "→".blue());

    // Copy packages directory structure but exclude hosts
    let packages_src = temp_path.join("packages");
    if packages_src.exists() {
        copy_dir_recursive(&packages_src, &paths.packages_dir)?;

        // Remove and recreate hosts directory
        let hosts_dir = paths.packages_dir.join("hosts");
        if hosts_dir.exists() {
            fs::remove_dir_all(&hosts_dir).context("Failed to remove hosts directory")?;
        }
        fs::create_dir_all(&hosts_dir).context("Failed to create hosts directory")?;
    }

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

    // Create new config.yaml for this machine
    let config_content = format!(
        r#"# Main configuration for dcli declarative package management
# Bootstrapped from BlackDon's configuration
# Edit this file to customize your system configuration

# Hostname of this machine
host: {}

# List of enabled modules
# Enable modules with: dcli module enable <module-name>
enabled_modules: []

# Additional packages not in any module
additional_packages: []

# Automatically remove unmanaged packages during sync
auto_prune: false

# Flatpak installation scope: "user" (default) or "system"
flatpak_scope: user
"#,
        hostname
    );

    fs::write(&paths.config_file, config_content).context("Failed to create config.yaml")?;
    println!("{} Created config.yaml", "✓".green());

    // Create host-specific package file
    println!("{} Creating host-specific package file...", "→".blue());

    let host_content = format!(
        r#"# Host-specific packages for {}
# Add packages unique to this machine (drivers, hardware-specific tools, etc.)
description: Packages specific to {}

# Packages to install on this host
packages: []

# Packages to exclude from base or modules on this host
exclude: []
"#,
        hostname, hostname
    );

    let host_file = paths.host_packages_file(&hostname);
    fs::write(&host_file, host_content).context("Failed to create host file")?;
    println!("  {} packages/hosts/{}.yaml", "✓".green(), hostname);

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
    println!("Next steps:");
    println!("  1. Review modules: dcli module list");
    println!("  2. Enable modules: dcli module enable <module-name>");
    println!("  3. Validate config: dcli validate");
    println!("  4. Preview sync: dcli sync --dry-run");
    println!();
    println!("Optional:");
    println!("  • Initialize your own git repo: dcli repo init");

    Ok(())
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
        } else {
            fs::copy(&src_path, &dst_path)
                .with_context(|| format!("Failed to copy file: {}", src_path.display()))?;
        }
    }

    Ok(())
}
