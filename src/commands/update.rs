use anyhow::{Context, Result};
use colored::*;
use std::io::{self, IsTerminal, Write};
use std::process::Command;

use crate::commands::update_check;
use crate::config::{load_config, ConfigPaths};
use crate::nix;

pub fn run(
    paths: &ConfigPaths,
    no_backup: bool,
    no_hooks: bool,
    devel: bool,
    no_nvidia: bool,
    check: bool,
    nvidia: bool,
    json: bool,
) -> Result<()> {
    if nvidia && json {
        anyhow::bail!("--nvidia cannot be combined with --json");
    }

    // Load config and create backend
    let config = load_config(paths)?;

    // NixOS: no native package manager. `dcli update` upgrades the nix profile,
    // regenerates the system module, and runs nixos-rebuild switch --upgrade
    // when `nix.nixos_enabled` is set.
    if crate::nix::nixos::is_nixos() {
        if check {
            println!();
            println!(
                "{}",
                "NixOS updates are applied with 'dcli update' (nix profile + nixos-rebuild --upgrade)."
                    .blue()
            );
            println!("Run 'dcli update' to apply them.");
            return Ok(());
        }

        if config.nix.enabled
            && config.nix.nix_profile_enabled
            && !config.nix.home_manager_enabled
        {
            crate::nix::nix_profile_upgrade(json, config.nix.allow_unfree)?;
        }

        if config.nix.nixos_enabled {
            return crate::commands::build::run(
                paths,
                crate::nix::nixos::RebuildAction::Update,
                json,
            );
        }
        return Ok(());
    }

    let backend = crate::backend::create_backend(&config)?;

    let mut nvidia_checked = false;
    if nvidia {
        crate::nvidia::check_only(&config)?;
        nvidia_checked = true;

        if !check {
            return Ok(());
        }
    }

    if check {
        if !json {
            println!();
            println!("{}", "Checking for updates...".blue().bold());
        }
        let report = update_check::collect(paths, &config, backend.as_ref());
        update_check::print_report(&report, json)?;

        if report.total_updates() == 0 {
            return Ok(());
        }

        // JSON is intended for scripts; never prompt or continue in that mode.
        if json {
            return Ok(());
        }

        if !io::stdin().is_terminal() {
            println!();
            println!(
                "{}",
                "Non-interactive input; not continuing. Run `dcli update` to apply updates."
                    .yellow()
            );
            return Ok(());
        }

        if !prompt_continue_update()? {
            println!();
            println!("{}", "Check only — no changes made.".yellow());
            return Ok(());
        }
    }

    println!();
    println!("{}", "=== System Update ===".blue().bold());

    // NVIDIA driver/kernel sync check (Fedora/dnf systems with the nvidia
    // section enabled). Runs before hooks and backups so a risky update is
    // stopped early. Skip it when `--check --nvidia` already reported it.
    if !no_nvidia && !nvidia_checked {
        crate::nvidia::pre_update_check(&config)?;
    }

    // Run pre-update hook
    if !no_hooks {
        run_pre_update_hook(paths, &config)?;
    }

    // Create backup unless --no-backup
    if !no_backup {
        match crate::commands::backup::create_backup_if_enabled(
            paths,
            "update",
            "dcli update autobackup",
        ) {
            Ok(true) => {
                println!();
            }
            Ok(false) => {
                // Backup disabled in config
                println!("{}", "System backup disabled in configuration".dimmed());
                println!();
            }
            Err(e) => {
                println!(
                    "{}",
                    format!("⚠ Warning: Failed to create system backup: {}", e).yellow()
                );
                println!("{}", "  Continuing with update...".yellow());
                println!();
            }
        }
    }

    // Run system update
    // Check if devel flag should be used (from CLI flag or config)
    // Note: devel flag only applies to pacman/AUR helpers
    let use_devel = devel || config.update_hooks.devel;

    if use_devel && config.package_manager == Some(crate::config::PackageManagerType::Pacman) {
        println!("{}", "  Using --devel flag to update VCS packages".dimmed());
        println!();
    }

    // Execute system update via backend
    let success = backend.system_update(use_devel)?;

    // NVIDIA module build for freshly installed kernels (Fedora/dnf). Runs even
    // when the upgrade reported errors, since a new kernel or driver may
    // already be installed. Never fails the whole update.
    if !no_nvidia {
        if let Err(e) = crate::nvidia::post_update_sync(&config) {
            println!();
            println!("{}", format!("⚠ NVIDIA module sync failed: {}", e).yellow());
        }
    }

    // Show completion message
    println!();
    if success {
        println!("{}", "✓ System update complete!".green());
    } else {
        println!("{}", "⚠ System update completed with errors".yellow());
        anyhow::bail!("Update failed");
    }

    // Update flatpak if installed
    if is_flatpak_installed() {
        println!();
        println!("{}", "=== Flatpak Update ===".blue().bold());

        // Keep flatpak's locale config in sync so locale extensions are updated.
        let scope_flag = match config.flatpak_scope {
            crate::config::FlatpakScope::User => "--user",
            crate::config::FlatpakScope::System => "--system",
        };
        crate::package::flatpak_configure_languages(scope_flag, &config.flatpak_languages)?;

        let flatpak_status = Command::new("flatpak")
            .args(["update", "-y"])
            .stdin(std::process::Stdio::inherit())
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit())
            .status()
            .context("Failed to run flatpak update")?;

        println!();
        if flatpak_status.success() {
            println!("{}", "✓ Flatpak update complete!".green());
        } else {
            println!("{}", "⚠ Flatpak update completed with errors".yellow());
        }
    }

    // Update Nix/Home Manager if enabled
    if config.nix.enabled && config.nix.home_manager_enabled {
        if nix::is_nix_installed() && nix::is_home_manager_installed() {
            println!();
            println!("{}", "=== Nix / Home Manager Update ===".blue().bold());

            match nix::home_manager_update(paths, &config) {
                Ok(()) => {
                    println!();
                    println!("{}", "✓ Nix / Home Manager update complete!".green());
                }
                Err(e) => {
                    println!();
                    println!(
                        "{}",
                        format!("⚠ Nix / Home Manager update completed with errors: {}", e).yellow()
                    );
                    println!("{}", "  Continuing with system update...".yellow());
                }
            }
        } else {
            println!();
            println!(
                "{}",
                "⚠ Nix/Home Manager is enabled in config but not installed. Run 'dcli nix install' first."
                    .yellow()
            );
        }
    }

    // Update Nix Profile if enabled (standalone, no home-manager)
    if config.nix.enabled && config.nix.nix_profile_enabled && !config.nix.home_manager_enabled {
        if nix::is_nix_installed() {
            println!();
            println!("{}", "=== Nix Profile Update ===".blue().bold());

            // If flakes are enabled, update flake inputs first
            if config.nix.flake_enabled {
                println!("{}", "  Updating nixpkgs flake input...".blue());
                let flake_status = std::process::Command::new("nix")
                    .args(["flake", "update", "nixpkgs"])
                    .stdin(std::process::Stdio::inherit())
                    .stdout(std::process::Stdio::inherit())
                    .stderr(std::process::Stdio::inherit())
                    .status()
                    .context("Failed to update nixpkgs flake input")?;

                if !flake_status.success() {
                    println!("{}", "⚠ Failed to update nixpkgs flake input, continuing with upgrade...".yellow());
                }
                println!();
            }

            match nix::nix_profile_upgrade(false, config.nix.allow_unfree) {
                Ok(true) => {
                    println!();
                    println!("{}", "✓ Nix Profile update complete!".green());
                }
                Ok(false) => {
                    println!();
                    println!(
                        "{}",
                        "⚠ Nix Profile update completed with errors".yellow()
                    );
                }
                Err(e) => {
                    println!();
                    println!(
                        "{}",
                        format!("⚠ Nix Profile update failed: {}", e).yellow()
                    );
                }
            }
        } else {
            println!();
            println!(
                "{}",
                "⚠ Nix is enabled in config but not installed. Install Nix to use nix profile."
                    .yellow()
            );
        }
    }
    // Run post-update hook
    if !no_hooks {
        run_post_update_hook(paths, &config)?;
    }


    Ok(())
}

fn prompt_continue_update() -> Result<bool> {
    println!();
    print!("Continue Update? [Y/n] ");
    io::stdout().flush()?;

    let mut input = String::new();
    let bytes_read = io::stdin().read_line(&mut input)?;
    if bytes_read == 0 {
        return Ok(false);
    }

    let choice = input.trim().to_lowercase();
    Ok(matches!(choice.as_str(), "" | "y" | "yes"))
}

fn is_flatpak_installed() -> bool {
    which::which("flatpak").is_ok()
}

fn run_pre_update_hook(paths: &ConfigPaths, config: &crate::config::Config) -> Result<()> {
    if config.update_hooks.pre_update.is_none() {
        return Ok(());
    }

    let hook_script = config.update_hooks.pre_update.as_ref().unwrap();
    let hook_path = if std::path::Path::new(hook_script).is_absolute() {
        std::path::PathBuf::from(hook_script)
    } else {
        paths.config_dir.join(hook_script)
    };

    if !hook_path.exists() || hook_path.is_dir() {
        return Ok(());
    }

    execute_update_hook(
        paths,
        "update_pre",
        &hook_path,
        &config.update_hooks.behavior,
        "Pre-update",
    )
}

fn run_post_update_hook(paths: &ConfigPaths, config: &crate::config::Config) -> Result<()> {
    if config.update_hooks.post_update.is_none() {
        return Ok(());
    }

    let hook_script = config.update_hooks.post_update.as_ref().unwrap();
    let hook_path = if std::path::Path::new(hook_script).is_absolute() {
        std::path::PathBuf::from(hook_script)
    } else {
        paths.config_dir.join(hook_script)
    };

    if !hook_path.exists() || hook_path.is_dir() {
        return Ok(());
    }

    execute_update_hook(
        paths,
        "update_post",
        &hook_path,
        &config.update_hooks.behavior,
        "Post-update",
    )
}

fn execute_update_hook(
    paths: &ConfigPaths,
    state_key: &str,
    hook_path: &std::path::Path,
    behavior: &str,
    hook_type: &str,
) -> Result<()> {
    use crate::commands::sync::{
        check_hook_status, mark_hook_executed, mark_hook_skipped, HookStatus,
    };
    use std::io::{self, Write};

    // Check hook status
    let status = check_hook_status(paths, state_key, &hook_path.to_path_buf())?;

    let should_run = match status {
        HookStatus::Executed => behavior == "always",
        HookStatus::Skipped => behavior == "always",
        HookStatus::Modified | HookStatus::NotRun => {
            if behavior == "skip" {
                false
            } else if behavior == "once" || behavior == "always" {
                true
            } else {
                // behavior == "ask"
                println!();
                println!("{}", format!("{} hook", hook_type).blue().bold());
                println!("  Script: {}", hook_path.display().to_string().dimmed());
                println!();
                print!("Run this hook? [Y/n/s] (Y=yes, n=no this time, s=skip permanently): ");
                io::stdout().flush()?;

                let mut input = String::new();
                io::stdin().read_line(&mut input)?;
                let choice = input.trim().to_lowercase();

                match choice.as_str() {
                    "n" => {
                        println!("{}", "Skipping this time".yellow());
                        false
                    }
                    "s" => {
                        println!("{}", "Marking as permanently skipped".yellow());
                        mark_hook_skipped(paths, state_key)?;
                        false
                    }
                    "" | "y" => true,
                    _ => {
                        println!("{}", "Invalid choice, skipping".yellow());
                        false
                    }
                }
            }
        }
    };

    if !should_run {
        return Ok(());
    }

    println!();
    println!(
        "{}",
        format!("Executing {} hook...", hook_type.to_lowercase()).blue()
    );

    let status = Command::new("sudo")
        .arg("bash")
        .arg(hook_path)
        .current_dir(&paths.config_dir)
        .stdin(std::process::Stdio::inherit())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::inherit())
        .status()
        .context("Failed to execute hook script")?;

    if !status.success() {
        anyhow::bail!("Hook script failed");
    }

    mark_hook_executed(paths, state_key, &hook_path.to_path_buf())?;
    println!("{}", "✓ Hook completed successfully".green());

    Ok(())
}
