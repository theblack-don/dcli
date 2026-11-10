//! `dcli build` — NixOS system commands backed by `nixos-rebuild`.
//!
//! This command group only exists on NixOS (like `dcli source` only exists on
//! Arch). It regenerates the dcli-managed NixOS module before every action so
//! the system always reflects the dcli host and module configuration.

use anyhow::Result;
use colored::*;

use crate::config::{load_config, Config, ConfigPaths};
use crate::nix::nixos::{self, RebuildAction};

/// Regenerate the dcli NixOS files, print a short summary, then run
/// `sudo nixos-rebuild <action>`.
pub fn run(paths: &ConfigPaths, action: RebuildAction, json: bool) -> Result<()> {
    let config = load_config(paths)?;
    nixos::ensure_enabled(&config)?;

    if action == RebuildAction::Rollback {
        return nixos::rebuild(action);
    }

    let result = nixos::write_files(paths, &config)?;

    if !json {
        println!(
            "  {} {} system package(s), {} module block(s), {} flake import(s)",
            "→".blue(),
            result.system_packages,
            result.config_blocks,
            result.imports.saturating_sub(result.config_blocks)
        );
        if !result.changed {
            println!("  {} system module is already up to date", "✓".green());
        }
        if let Some(warning) = nixos::configuration_import_warning(paths) {
            println!();
            println!("{} {}", "⚠".yellow(), warning);
        }
    }

    nixos::rebuild(action)
}

/// Called by `dcli sync` when `nix.nixos_enabled = true`:
/// regenerate the system module and run `nixos-rebuild switch`.
pub fn sync_system(paths: &ConfigPaths, config: &Config, json: bool) -> Result<()> {
    let result = nixos::write_files(paths, config)?;

    if !json {
        println!();
        println!("{}", "NixOS system".bold());
        println!(
            "  {} {} system package(s), {} module block(s), {} flake import(s)",
            "→".blue(),
            result.system_packages,
            result.config_blocks,
            result.imports.saturating_sub(result.config_blocks)
        );
        println!(
            "  {} {}",
            "→".blue(),
            paths.nixos_system_file().display()
        );
        if let Some(warning) = nixos::configuration_import_warning(paths) {
            println!();
            println!("{} {}", "⚠".yellow(), warning);
        }
    }

    nixos::rebuild(RebuildAction::Switch)
}

/// `dcli build status` — show integration state without rebuilding.
pub fn status(paths: &ConfigPaths, json: bool) -> Result<()> {
    let config = load_config(paths)?;
    if json {
        // JSON status is intentionally small; the human output follows the
        // rest of dcli's status commands.
        let enabled = config.nix.nixos_enabled;
        let installed = nixos::is_nixos();
        println!(
            "{}",
            serde_json::json!({
                "nixos": installed,
                "nixos_enabled": enabled,
                "system_module": paths.nixos_system_file(),
                "inputs_file": paths.nixos_inputs_file(),
            })
        );
        return Ok(());
    }

    nixos::status(paths, &config)
}
