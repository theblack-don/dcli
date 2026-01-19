use anyhow::{Context, Result};
use colored::*;
use std::fs;
use std::io::{self, Write};
use std::path::Path;

use crate::config::ConfigPaths;

/// User-facing documentation files to include in arch-config
const USER_DOCS: &[&str] = &[
    "CHEAT-SHEET.md",
    "DCLI-LUA-API.md",
    "DIRECTORY-MODULES.md",
    "LUA-HOSTS.md",
    "LUA-MODULES.md",
    "SERVICES.md",
];

/// Initialize arch-config directory structure
pub fn run(paths: &ConfigPaths, bootstrap_blackdon: bool, advanced_lua: bool) -> Result<()> {
    if bootstrap_blackdon {
        return bootstrap_blackdon_config(paths);
    }

    if advanced_lua {
        return run_advanced_lua(paths);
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

    // Copy user-facing documentation
    println!("{} Copying documentation...", "→".blue());
    copy_user_docs(&paths.config_dir)?;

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
    println!("  docs/                → dcli documentation");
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

/// Initialize arch-config with advanced Lua configuration
fn run_advanced_lua(paths: &ConfigPaths) -> Result<()> {
    println!(
        "{}",
        "=== Initializing arch-config (Advanced Lua Mode) ===".blue()
    );
    println!();
    println!(
        "{}",
        "This will set up your configuration using Lua files instead of YAML.".cyan()
    );
    println!(
        "{}",
        "Lua files allow dynamic, conditional configuration based on hardware,".cyan()
    );
    println!("{}", "hostname, and system state.".cyan());
    println!();

    // Check if already exists
    if paths.config_dir.exists() {
        println!("{}", "arch-config directory already exists".yellow());
        println!("Location: {}", paths.config_dir.display());
        print!("Reinitialize with Lua config? [y/N] ");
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

    // Copy user-facing documentation
    println!("{} Copying documentation...", "→".blue());
    copy_user_docs(&paths.config_dir)?;

    // Create .gitignore for state directory
    let state_gitignore = paths.state_dir.join(".gitignore");
    if !state_gitignore.exists() {
        println!("{} Creating state/.gitignore...", "→".blue());
        fs::write(&state_gitignore, "# Ignore all state files\n*\n")
            .context("Failed to create state/.gitignore")?;
        println!("  {} state/.gitignore", "✓".green());
    }

    // Create/update .gitignore
    let root_gitignore = paths.config_dir.join(".gitignore");
    let gitignore_content = "# System packages merged from host (auto-generated, host-specific)\nsystem-packages-*.yaml\n";
    if !root_gitignore.exists() {
        println!("{} Creating .gitignore...", "→".blue());
        fs::write(&root_gitignore, gitignore_content).context("Failed to create .gitignore")?;
        println!("  {} .gitignore", "✓".green());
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

    // Detect backup tool
    let backup_tool = detect_backup_tool();

    // Create config.lua (main config file)
    let config_lua = paths.config_dir.join("config.lua");
    if !config_lua.exists() {
        println!("{} Creating config.lua...", "→".blue());

        let config_content = format!(
            r#"-- dcli configuration
-- This is a dynamic Lua configuration that adapts to your system
-- See LUA-HOSTS.md for full documentation

local hostname = dcli.system.hostname()
local is_laptop = dcli.hardware.is_laptop()
local memory_mb = dcli.system.memory_total_mb()

dcli.log.info(string.format("Loading config for %s (%d MB RAM)", hostname, memory_mb))

-- ═══════════════════════════════════════════════════════════════════
-- MODULE SELECTION
-- ═══════════════════════════════════════════════════════════════════

local enabled_modules = {{
    "base",
    -- Add your modules here
}}

-- Example: Add GPU drivers based on hardware detection
-- if dcli.hardware.has_nvidia() then
--     table.insert(enabled_modules, "nvidia-drivers")
-- elseif dcli.hardware.has_amd_gpu() then
--     table.insert(enabled_modules, "amd-drivers")
-- end

-- Example: Add laptop-specific modules
-- if is_laptop then
--     table.insert(enabled_modules, "laptop-power")
-- end

-- ═══════════════════════════════════════════════════════════════════
-- SERVICES
-- ═══════════════════════════════════════════════════════════════════

local services = {{
    enabled = {{}},
    disabled = {{}},
}}

-- Example: Enable docker if module is enabled
-- if dcli.util.contains(enabled_modules, "docker") then
--     table.insert(services.enabled, "docker.service")
-- end

-- ═══════════════════════════════════════════════════════════════════
-- RETURN CONFIGURATION
-- ═══════════════════════════════════════════════════════════════════

return {{
    host = hostname,
    description = "{desc}",

    enabled_modules = enabled_modules,

    -- Host-specific packages (in addition to modules)
    packages = {{}},

    -- Packages to exclude from modules
    exclude = {{}},

    -- Services configuration
    services = services,

    -- Default applications
    default_apps = {{
        browser = "firefox",
        terminal = "kitty",
        text_editor = "code",
        file_manager = "thunar",
    }},

    -- Settings
    flatpak_scope = "user",
    auto_prune = false,
    module_processing = is_laptop and "sequential" or "parallel",
    aur_helper = "paru",

    -- Backup settings
    config_backups = {{
        enabled = true,
        max_backups = 5,
    }},

    system_backups = {{
        enabled = true,
        backup_on_sync = true,
        backup_on_update = true,
        tool = "{backup_tool}",
        snapper_config = "root",
    }},
}}
"#,
            desc = machine_desc,
            backup_tool = backup_tool,
        );

        fs::write(&config_lua, config_content).context("Failed to create config.lua")?;
        println!("  {} config.lua", "✓".green());
    } else {
        println!("  {} config.lua already exists", "→".yellow());
    }

    // Create base.lua module
    let base_module = paths.config_dir.join("modules/base.lua");
    if !base_module.exists() {
        println!("{} Creating modules/base.lua...", "→".blue());

        let base_content = r#"-- Base system packages
-- These packages are included regardless of host or modules
-- Uses Lua for conditional package selection based on hardware

local packages = {
    -- Essential base system
    "base",
    "base-devel",

    -- Kernel (uncomment the one you use)
    -- "linux",              -- Standard kernel
    -- "linux-zen",          -- Zen kernel (optimized for desktop)
    -- "linux-lts",          -- Long-term support kernel

    -- Firmware
    -- "linux-firmware",

    -- Basic tools
    -- "git",
    -- "vim",
    -- "neovim",
    -- "htop",

    -- dcli dependencies
    "paru",        -- AUR helper
    "fzf",         -- Fuzzy finder (for dcli TUI)
    "timeshift",   -- System backup tool
}

-- Add CPU microcode based on vendor
local cpu = dcli.hardware.cpu_vendor()
if cpu == "intel" then
    dcli.log.info("Intel CPU detected - adding intel-ucode")
    table.insert(packages, "intel-ucode")
elseif cpu == "amd" then
    dcli.log.info("AMD CPU detected - adding amd-ucode")
    table.insert(packages, "amd-ucode")
end

return {
    description = "Base system packages",
    packages = packages,
}
"#;

        fs::write(&base_module, base_content).context("Failed to create base.lua")?;
        println!("  {} modules/base.lua", "✓".green());
    } else {
        println!("  {} modules/base.lua already exists", "→".yellow());
    }

    // Create example hardware module
    let hardware_module = paths.config_dir.join("modules/hardware.lua");
    if !hardware_module.exists() {
        println!("{} Creating modules/hardware.lua...", "→".blue());

        let hardware_content = r#"-- Hardware detection module
-- Automatically installs drivers based on detected hardware

local packages = {}
local description_parts = {}

-- ═══════════════════════════════════════════════════════════════════
-- GPU DRIVERS
-- ═══════════════════════════════════════════════════════════════════

if dcli.hardware.has_nvidia() then
    dcli.log.info("NVIDIA GPU detected")
    table.insert(description_parts, "NVIDIA")

    -- Proprietary drivers
    table.insert(packages, "nvidia")
    table.insert(packages, "nvidia-utils")
    table.insert(packages, "nvidia-settings")
    table.insert(packages, "lib32-nvidia-utils")
end

if dcli.hardware.has_amd_gpu() then
    dcli.log.info("AMD GPU detected")
    table.insert(description_parts, "AMD GPU")

    table.insert(packages, "mesa")
    table.insert(packages, "vulkan-radeon")
    table.insert(packages, "lib32-vulkan-radeon")
    table.insert(packages, "libva-mesa-driver")
end

if dcli.hardware.has_intel_gpu() then
    dcli.log.info("Intel GPU detected")
    table.insert(description_parts, "Intel GPU")

    table.insert(packages, "mesa")
    table.insert(packages, "vulkan-intel")
    table.insert(packages, "intel-media-driver")
end

-- ═══════════════════════════════════════════════════════════════════
-- LAPTOP PACKAGES
-- ═══════════════════════════════════════════════════════════════════

if dcli.hardware.is_laptop() then
    dcli.log.info("Laptop detected - adding power management")
    table.insert(description_parts, "Laptop")

    table.insert(packages, "tlp")
    table.insert(packages, "tlp-rdw")
    table.insert(packages, "powertop")
    table.insert(packages, "acpi")
end

-- Build description
local description = "Hardware drivers"
if #description_parts > 0 then
    description = description .. " (" .. table.concat(description_parts, ", ") .. ")"
end

-- Services for laptop
local services = { enabled = {}, disabled = {} }
if dcli.hardware.is_laptop() then
    table.insert(services.enabled, "tlp.service")
    table.insert(services.disabled, "power-profiles-daemon.service")
end

return {
    description = description,
    packages = packages,
    services = services,
}
"#;

        fs::write(&hardware_module, hardware_content).context("Failed to create hardware.lua")?;
        println!("  {} modules/hardware.lua", "✓".green());
    }

    // Create example gaming module
    let gaming_module = paths.config_dir.join("modules/gaming.lua");
    if !gaming_module.exists() {
        println!("{} Creating modules/gaming.lua (example)...", "→".blue());

        let gaming_content = r#"-- Gaming module example
-- Delete or customize this file

local packages = {
    "steam",
    "lutris",
    "gamemode",
    "lib32-gamemode",
    "mangohud",
    "lib32-mangohud",
}

-- Add Wine for non-native games
table.insert(packages, "wine")
table.insert(packages, "wine-mono")
table.insert(packages, "winetricks")

-- Add Discord via Flatpak
table.insert(packages, "flatpak:com.discordapp.Discord")

return {
    description = "Gaming packages",
    packages = packages,
    conflicts = { "minimal" },

    services = {
        enabled = { "gamemode.service" },
    },
}
"#;

        fs::write(&gaming_module, gaming_content).context("Failed to create gaming.lua")?;
        println!("  {} modules/gaming.lua (example)", "✓".green());
    }

    println!();
    println!(
        "{}",
        "✓ arch-config initialized with Lua configuration!".green()
    );
    println!();
    println!("{}", "Structure:".bold());
    println!("  config.lua           → Main configuration (dynamic)");
    println!("  modules/base.lua     → Base packages with hardware detection");
    println!("  modules/hardware.lua → Auto-detected GPU/laptop drivers");
    println!("  modules/gaming.lua   → Example gaming module");
    println!("  scripts/             → Hook scripts");
    println!("  docs/                → dcli documentation");
    println!();
    println!("{}", "Available dcli APIs in Lua:".bold());
    println!("  dcli.hardware        → cpu_vendor(), has_nvidia(), is_laptop(), etc.");
    println!("  dcli.system          → hostname(), memory_total_mb(), cpu_cores(), etc.");
    println!("  dcli.package         → is_installed(), version(), flatpak_installed()");
    println!("  dcli.env             → home(), user(), config_dir()");
    println!("  dcli.util            → contains(), extend(), merge()");
    println!("  dcli.log             → info(), warn(), debug(), error()");
    println!();
    println!("Next steps:");
    println!("  1. Edit config: {}", "config.lua".cyan());
    println!("  2. Review modules: {}", "dcli module list".cyan());
    println!(
        "  3. Enable hardware module: {}",
        "dcli module enable hardware".cyan()
    );
    println!("  4. Validate: {}", "dcli validate".cyan());
    println!("  5. Preview: {}", "dcli sync --dry-run".cyan());
    println!();
    println!("Documentation:");
    println!(
        "  • See {} for Lua module API reference",
        "LUA-MODULES.md".cyan()
    );
    println!(
        "  • See {} for host config documentation",
        "LUA-HOSTS.md".cyan()
    );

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

    // Copy user-facing documentation
    println!("{} Copying documentation...", "→".blue());
    copy_user_docs(&paths.config_dir)?;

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
    println!("  docs/                → dcli documentation");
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

/// Copy user-facing documentation to arch-config/docs
fn copy_user_docs(config_dir: &Path) -> Result<()> {
    // Find the dcli installation directory by looking for the docs folder
    // Try common locations: relative to executable, or /usr/share/dcli
    let exe_path = std::env::current_exe().ok();
    let possible_paths = [
        // Development: relative to executable (target/debug or target/release)
        exe_path
            .as_ref()
            .and_then(|p| p.parent())
            .and_then(|p| p.parent())
            .and_then(|p| p.parent())
            .map(|p| p.join("docs")),
        // Installed: /usr/share/dcli/docs
        Some(std::path::PathBuf::from("/usr/share/dcli/docs")),
        // Local install: ~/.local/share/dcli/docs
        dirs::data_local_dir().map(|p| p.join("dcli/docs")),
    ];

    let docs_src = possible_paths
        .into_iter()
        .flatten()
        .find(|p| p.exists() && p.is_dir());

    let Some(docs_src) = docs_src else {
        println!(
            "  {} Documentation not found, skipping docs copy",
            "→".yellow()
        );
        return Ok(());
    };

    let docs_dest = config_dir.join("docs");
    fs::create_dir_all(&docs_dest).context("Failed to create docs directory")?;

    let mut copied = 0;
    for doc_file in USER_DOCS {
        let src_file = docs_src.join(doc_file);
        let dest_file = docs_dest.join(doc_file);

        if src_file.exists() {
            fs::copy(&src_file, &dest_file)
                .with_context(|| format!("Failed to copy {}", doc_file))?;
            copied += 1;
        }
    }

    if copied > 0 {
        println!("  {} docs/ ({} files)", "✓".green(), copied);
    }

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
