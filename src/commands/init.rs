use anyhow::{Context, Result};
use colored::*;
use std::fs;
use std::io::{self, Write};

use crate::config::ConfigPaths;

/// Initialize arch-config directory structure
pub fn run(paths: &ConfigPaths) -> Result<()> {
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
