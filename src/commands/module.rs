use anyhow::{Context, Result};
use colored::*;
use serde::Serialize;
use std::io::{self, Write};

use crate::config::{load_config, ConfigPaths};
use crate::module::ModuleManager;

#[derive(Serialize)]
struct ModuleListOutput {
    modules: Vec<ModuleJsonInfo>,
}

#[derive(Serialize)]
struct ModuleJsonInfo {
    name: String,
    description: String,
    package_count: usize,
    conflicts: Vec<String>,
    enabled: bool,
    category: Option<String>,
}

#[derive(Serialize)]
struct ModuleActionOutput {
    success: bool,
    message: String,
    module: String,
    action: String,
}

pub fn list(paths: &ConfigPaths, json: bool) -> Result<()> {
    let config = load_config(paths)?;
    let module_manager = ModuleManager::new(paths.clone());
    let modules = module_manager.list_modules()?;

    if modules.is_empty() {
        if json {
            println!(
                "{}",
                serde_json::to_string_pretty(&ModuleListOutput { modules: vec![] })?
            );
        } else {
            println!("{}", "No modules found".yellow());
        }
        return Ok(());
    }

    if json {
        // JSON output
        let module_infos: Vec<ModuleJsonInfo> = modules
            .iter()
            .map(|module| {
                let is_enabled = config.enabled_modules.contains(&module.name);
                let category = if module.name.contains('/') {
                    Some(module.name.split('/').next().unwrap().to_string())
                } else {
                    None
                };

                ModuleJsonInfo {
                    name: module.name.clone(),
                    description: module.description.clone(),
                    package_count: module.package_count,
                    conflicts: module.conflicts.clone(),
                    enabled: is_enabled,
                    category,
                }
            })
            .collect();

        let output = ModuleListOutput {
            modules: module_infos,
        };
        println!("{}", serde_json::to_string_pretty(&output)?);
    } else {
        // Human-readable output
        println!("{}", "=== Available Modules ===".blue().bold());
        println!();

        // Group modules by category
        let mut root_modules = Vec::new();
        let mut categorized: std::collections::HashMap<String, Vec<_>> =
            std::collections::HashMap::new();

        for module in modules {
            let is_enabled = config.enabled_modules.contains(&module.name);

            if module.name.contains('/') {
                let category = module.name.split('/').next().unwrap().to_string();
                categorized
                    .entry(category)
                    .or_default()
                    .push((module, is_enabled));
            } else {
                root_modules.push((module, is_enabled));
            }
        }

        // Display root-level modules
        for (module, is_enabled) in root_modules {
            display_module(&module, is_enabled);
        }

        // Display categorized modules
        let mut categories: Vec<_> = categorized.keys().collect();
        categories.sort();

        for category in categories {
            println!("{}", format!("{}:", category).cyan().bold());
            for (module, is_enabled) in &categorized[category] {
                let short_name = module.name.split('/').last().unwrap();
                print!("  ");
                display_module_inline(
                    short_name,
                    &module.description,
                    module.package_count,
                    *is_enabled,
                );
            }
            println!();
        }
    }

    Ok(())
}

fn display_module(module: &crate::module::ModuleInfo, is_enabled: bool) {
    let status = if is_enabled {
        "enabled".green()
    } else {
        "disabled".yellow()
    };

    println!("  {} [{}]", module.name.blue(), status);
    if !module.description.is_empty() {
        println!("    {}", module.description);
    }
    println!("    Packages: {}", module.package_count);

    if !module.conflicts.is_empty() {
        println!(
            "    {}: {}",
            "Conflicts with".red(),
            module.conflicts.join(", ")
        );
    }

    println!();
}

fn display_module_inline(name: &str, description: &str, pkg_count: usize, is_enabled: bool) {
    let status = if is_enabled {
        "enabled".green()
    } else {
        "disabled".yellow()
    };

    println!("{} [{}]", name.blue(), status);
    if !description.is_empty() {
        println!("      {}", description);
    }
    println!("      Packages: {}", pkg_count);
    println!();
}

pub fn enable(paths: &ConfigPaths, module_name: &str, json: bool) -> Result<()> {
    let spinner = if !json {
        Some(crate::progress::create_spinner("Checking module..."))
    } else {
        None
    };

    let mut config = load_config(paths)?;
    let module_manager = ModuleManager::new(paths.clone());

    // Resolve module path
    let resolved_name = module_manager.resolve_module_path(module_name)?;

    // Check if already enabled
    if config.enabled_modules.contains(&resolved_name) {
        let message = format!("Module '{}' is already enabled", resolved_name);
        if json {
            let output = ModuleActionOutput {
                success: false,
                message,
                module: resolved_name,
                action: "enable".to_string(),
            };
            println!("{}", serde_json::to_string_pretty(&output)?);
        } else {
            if let Some(s) = spinner {
                s.finish_with_message(message);
            }
        }
        return Ok(());
    }

    // Check for conflicts
    let conflicts = module_manager.check_conflicts(&resolved_name, &config.enabled_modules)?;

    // Finish spinner before any prompts
    if let Some(s) = spinner {
        if conflicts.is_empty() {
            s.finish_and_clear();
        } else {
            s.finish_and_clear();
        }
    }

    if !conflicts.is_empty() {
        if json {
            let output = ModuleActionOutput {
                success: false,
                message: format!(
                    "Module '{}' conflicts with enabled module(s): {}",
                    resolved_name,
                    conflicts.join(", ")
                ),
                module: resolved_name,
                action: "enable".to_string(),
            };
            println!("{}", serde_json::to_string_pretty(&output)?);
            return Ok(());
        } else {
            println!(
                "{}",
                format!(
                    "Module '{}' conflicts with enabled module(s): {}",
                    resolved_name,
                    conflicts.join(", ")
                )
                .red()
            );

            print!("Disable conflicting module(s)? [y/N] ");
            io::stdout().flush()?;

            let mut input = String::new();
            io::stdin().read_line(&mut input)?;

            if input.trim().to_lowercase() == "y" {
                for conflict in conflicts {
                    config.enabled_modules.retain(|m| m != &conflict);
                    println!("{}", format!("Disabled module '{}'", conflict).yellow());
                }
            } else {
                println!("{}", "Cancelled".yellow());
                return Ok(());
            }
        }
    }

    // Enable module
    config.enabled_modules.push(resolved_name.clone());

    // Save config
    save_config(paths, &config)?;

    if json {
        let output = ModuleActionOutput {
            success: true,
            message: format!("Enabled module '{}'", resolved_name),
            module: resolved_name,
            action: "enable".to_string(),
        };
        println!("{}", serde_json::to_string_pretty(&output)?);
    } else {
        println!(
            "{}",
            format!("✓ Enabled module '{}'", resolved_name).green()
        );
        println!();

        // Prompt to sync
        print!("Run sync now to install packages? [Y/n] ");
        io::stdout().flush()?;

        let mut input = String::new();
        io::stdin().read_line(&mut input)?;
        let input = input.trim().to_lowercase();

        if input.is_empty() || input == "y" || input == "yes" {
            println!();
            // Run sync command
            crate::commands::sync::run(paths, false, false, false, false, false, false)?;
        } else {
            println!("Skipped sync. Run 'dcli sync' later to install packages.");
        }
    }

    Ok(())
}

pub fn disable(paths: &ConfigPaths, module_name: &str, json: bool) -> Result<()> {
    let mut config = load_config(paths)?;
    let module_manager = ModuleManager::new(paths.clone());

    // Resolve module path
    let resolved_name = module_manager.resolve_module_path(module_name)?;

    // Check if enabled
    if !config.enabled_modules.contains(&resolved_name) {
        let message = format!("Module '{}' is not enabled", resolved_name);
        if json {
            let output = ModuleActionOutput {
                success: false,
                message,
                module: resolved_name,
                action: "disable".to_string(),
            };
            println!("{}", serde_json::to_string_pretty(&output)?);
        } else {
            println!("{}", message.yellow());
        }
        return Ok(());
    }

    // Disable module
    config.enabled_modules.retain(|m| m != &resolved_name);

    // Save config
    save_config(paths, &config)?;

    if json {
        let output = ModuleActionOutput {
            success: true,
            message: format!("Disabled module '{}'", resolved_name),
            module: resolved_name,
            action: "disable".to_string(),
        };
        println!("{}", serde_json::to_string_pretty(&output)?);
    } else {
        println!(
            "{}",
            format!("✓ Disabled module '{}'", resolved_name).green()
        );
        println!("Run 'dcli sync --prune' to remove packages");
    }

    Ok(())
}

pub fn enable_interactive(paths: &ConfigPaths) -> Result<()> {
    let config = load_config(paths)?;
    let module_manager = ModuleManager::new(paths.clone());
    let all_modules = module_manager.list_modules()?;

    // Filter to disabled modules
    let disabled: Vec<_> = all_modules
        .iter()
        .filter(|m| !config.enabled_modules.contains(&m.name))
        .collect();

    if disabled.is_empty() {
        println!("{}", "All modules are already enabled".yellow());
        return Ok(());
    }

    println!("{}", "=== Select Modules to Enable ===".blue().bold());
    println!();
    println!("Enter the numbers of modules to enable (comma or space separated):");
    println!();

    for (i, module) in disabled.iter().enumerate() {
        println!("  {}) {}", format!("{}", i + 1).cyan(), module.name);
        println!("     {}", module.description);
        println!();
    }

    print!("Selection (or 'q' to quit): ");
    io::stdout().flush()?;

    let mut input = String::new();
    io::stdin().read_line(&mut input)?;

    let input = input.trim();
    if input == "q" || input.is_empty() {
        println!("{}", "Cancelled".yellow());
        return Ok(());
    }

    // Parse selection
    let selections: Vec<usize> = input
        .replace(',', " ")
        .split_whitespace()
        .filter_map(|s| s.parse().ok())
        .collect();

    let mut enabled_count = 0;
    for sel in selections {
        if sel > 0 && sel <= disabled.len() {
            let module = &disabled[sel - 1];
            if let Err(e) = enable(paths, &module.name, false) {
                eprintln!(
                    "{}",
                    format!("Failed to enable '{}': {}", module.name, e).red()
                );
            } else {
                enabled_count += 1;
            }
        }
    }

    if enabled_count > 0 {
        println!();
        println!("{}", format!("Enabled {} module(s)", enabled_count).green());
        println!("Run 'dcli sync' to install packages");
    }

    Ok(())
}

pub fn disable_interactive(paths: &ConfigPaths) -> Result<()> {
    let config = load_config(paths)?;

    if config.enabled_modules.is_empty() {
        println!("{}", "No modules are currently enabled".yellow());
        return Ok(());
    }

    let module_manager = ModuleManager::new(paths.clone());
    let all_modules = module_manager.list_modules()?;

    // Build a map for quick lookups
    let module_map: std::collections::HashMap<_, _> =
        all_modules.iter().map(|m| (m.name.clone(), m)).collect();

    println!("{}", "=== Select Modules to Disable ===".blue().bold());
    println!();
    println!("Enter the numbers of modules to disable (comma or space separated):");
    println!();

    for (i, module_name) in config.enabled_modules.iter().enumerate() {
        println!("  {}) {}", format!("{}", i + 1).cyan(), module_name);
        if let Some(module) = module_map.get(module_name) {
            println!("     {}", module.description);
        }
        println!();
    }

    print!("Selection (or 'q' to quit): ");
    io::stdout().flush()?;

    let mut input = String::new();
    io::stdin().read_line(&mut input)?;

    let input = input.trim();
    if input == "q" || input.is_empty() {
        println!("{}", "Cancelled".yellow());
        return Ok(());
    }

    // Parse selection
    let selections: Vec<usize> = input
        .replace(',', " ")
        .split_whitespace()
        .filter_map(|s| s.parse().ok())
        .collect();

    let mut disabled_count = 0;
    for sel in selections {
        if sel > 0 && sel <= config.enabled_modules.len() {
            let module_name = &config.enabled_modules[sel - 1];
            if let Err(e) = disable(paths, module_name, false) {
                eprintln!(
                    "{}",
                    format!("Failed to disable '{}': {}", module_name, e).red()
                );
            } else {
                disabled_count += 1;
            }
        }
    }

    if disabled_count > 0 {
        println!();
        println!(
            "{}",
            format!("Disabled {} module(s)", disabled_count).green()
        );
        println!("Run 'dcli sync --prune' to remove packages");
    }

    Ok(())
}

fn save_config(paths: &ConfigPaths, config: &crate::config::Config) -> Result<()> {
    let yaml = serde_yaml::to_string(config).context("Failed to serialize config")?;
    std::fs::write(&paths.config_file, yaml).context("Failed to write config file")?;
    Ok(())
}
