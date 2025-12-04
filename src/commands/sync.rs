use anyhow::{Context, Result};
use colored::*;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::io::{self, Write};

use crate::config::{load_config, ConfigPaths, ConstraintType, FlatpakScope, PackageType};
use crate::package::{Package, PackageManager};

#[derive(Serialize)]
struct SyncOutput {
    success: bool,
    dry_run: bool,
    summary: SyncSummary,
    actions: SyncActions,
}

#[derive(Serialize)]
struct SyncSummary {
    to_install: usize,
    to_upgrade: usize,
    to_downgrade: usize,
    to_remove: usize,
    flatpak_to_install: usize,
    flatpak_to_remove: usize,
}

#[derive(Serialize)]
struct SyncActions {
    install: Vec<String>,
    upgrade: Vec<String>,
    downgrade: Vec<DowngradeInfo>,
    remove: Vec<String>,
    flatpak_install: Vec<String>,
    flatpak_remove: Vec<String>,
}

#[derive(Serialize, Clone)]
struct DowngradeInfo {
    package: String,
    current_version: String,
    target_version: String,
}

pub fn run(
    paths: &ConfigPaths,
    dry_run: bool,
    prune: bool,
    force: bool,
    no_backup: bool,
    no_hooks: bool,
    json: bool,
) -> Result<()> {
    // Pre-flight validation check (similar to NixOS rebuild)
    if !json {
        println!("{}", "Running pre-flight validation...".blue());
    }

    let validation_errors = run_preflight_validation(paths, json)?;

    if validation_errors > 0 {
        if !json {
            println!();
            println!("{}", "✗ Validation failed - refusing to sync".red().bold());
            println!();
            println!("Fix the errors above before running 'dcli sync'.");
            println!("You can run 'dcli validate' to see detailed validation results.");
        }
        anyhow::bail!("Validation failed with {} error(s)", validation_errors);
    }

    if !json {
        println!("{}", "✓ Validation passed".green());
        println!();
    }

    // Load configuration
    let config = load_config(paths)?;
    let pkg_manager = PackageManager::new(paths.clone());

    // Use auto_prune from config if prune flag not explicitly set
    let should_prune = prune || config.auto_prune;

    if !json {
        println!("{}", "Loading package configuration...".blue());
    }

    // Get declared packages
    let declared = pkg_manager.get_declared_packages(&config)?;

    // Get installed packages
    let installed_pacman = pkg_manager.get_installed_pacman_packages()?;
    let flatpak_scope = match config.flatpak_scope {
        FlatpakScope::User => "--user",
        FlatpakScope::System => "--system",
    };
    let installed_flatpaks = pkg_manager.get_installed_flatpaks(flatpak_scope)?;

    // Create maps for quick lookup
    let installed_pacman_map: HashMap<String, String> = installed_pacman.into_iter().collect();

    let installed_flatpak_set: HashSet<String> = installed_flatpaks.into_iter().collect();

    // Build sync plan
    let mut to_install: Vec<String> = Vec::new();
    let mut to_upgrade: Vec<String> = Vec::new();
    let mut to_downgrade: Vec<DowngradeInfo> = Vec::new();
    let mut flatpak_to_install: Vec<String> = Vec::new();

    for pkg in &declared {
        match pkg.package_type {
            PackageType::Flatpak => {
                if !installed_flatpak_set.contains(&pkg.name) {
                    flatpak_to_install.push(pkg.name.clone());
                }
            }
            PackageType::Pacman => {
                if let Some(installed_ver) = installed_pacman_map.get(&pkg.name) {
                    // Package installed, check version constraints
                    match &pkg.constraint_type {
                        ConstraintType::Latest => {
                            // No action needed
                        }
                        ConstraintType::Exact if pkg.version.is_some() => {
                            let target_ver = pkg.version.as_ref().unwrap();
                            if installed_ver != target_ver {
                                let cmp = compare_versions(installed_ver, target_ver)?;
                                if cmp > 0 {
                                    // Need to downgrade
                                    to_downgrade.push(DowngradeInfo {
                                        package: pkg.name.clone(),
                                        current_version: installed_ver.clone(),
                                        target_version: target_ver.clone(),
                                    });
                                } else {
                                    // Need to upgrade
                                    to_upgrade.push(format!("{}={}", pkg.name, target_ver));
                                }
                            }
                        }
                        ConstraintType::Minimum if pkg.version.is_some() => {
                            let target_ver = pkg.version.as_ref().unwrap();
                            let cmp = compare_versions(installed_ver, target_ver)?;
                            if cmp < 0 {
                                // Need to upgrade
                                to_upgrade.push(format!("{}={}", pkg.name, target_ver));
                            }
                        }
                        ConstraintType::Maximum if pkg.version.is_some() => {
                            let target_ver = pkg.version.as_ref().unwrap();
                            let cmp = compare_versions(installed_ver, target_ver)?;
                            if cmp >= 0 {
                                // Need to downgrade
                                to_downgrade.push(DowngradeInfo {
                                    package: pkg.name.clone(),
                                    current_version: installed_ver.clone(),
                                    target_version: target_ver.clone(),
                                });
                            }
                        }
                        _ => {}
                    }
                } else {
                    // Package not installed
                    if pkg.constraint_type == ConstraintType::Exact && pkg.version.is_some() {
                        to_install.push(format!("{}={}", pkg.name, pkg.version.as_ref().unwrap()));
                    } else {
                        to_install.push(pkg.name.clone());
                    }
                }
            }
        }
    }

    // Find packages to remove (if pruning)
    let mut to_remove: Vec<String> = Vec::new();
    let mut flatpak_to_remove: Vec<String> = Vec::new();

    if should_prune {
        // Load state file to find packages we manage
        if let Ok(state) = load_state_file(paths) {
            let declared_names: HashSet<String> = declared.iter().map(|p| p.name.clone()).collect();

            for state_pkg in state.packages {
                if !declared_names.contains(&state_pkg.name) {
                    match state_pkg.pkg_type.as_deref() {
                        Some("flatpak") => {
                            if installed_flatpak_set.contains(&state_pkg.name) {
                                flatpak_to_remove.push(state_pkg.name);
                            }
                        }
                        _ => {
                            // Pacman package (default)
                            if installed_pacman_map.contains_key(&state_pkg.name) {
                                to_remove.push(state_pkg.name);
                            }
                        }
                    }
                }
            }
        }
    }

    // Display summary
    if json {
        let output = SyncOutput {
            success: true,
            dry_run,
            summary: SyncSummary {
                to_install: to_install.len(),
                to_upgrade: to_upgrade.len(),
                to_downgrade: to_downgrade.len(),
                to_remove: to_remove.len(),
                flatpak_to_install: flatpak_to_install.len(),
                flatpak_to_remove: flatpak_to_remove.len(),
            },
            actions: SyncActions {
                install: to_install.clone(),
                upgrade: to_upgrade.clone(),
                downgrade: to_downgrade.clone(),
                remove: to_remove.clone(),
                flatpak_install: flatpak_to_install.clone(),
                flatpak_remove: flatpak_to_remove.clone(),
            },
        };
        println!("{}", serde_json::to_string_pretty(&output)?);

        if dry_run {
            return Ok(());
        }
    } else {
        // Human-readable output
        println!();
        println!("{}", "=== Sync Summary ===".blue());

        if !to_install.is_empty() {
            println!(
                "{}",
                format!("Packages to install: {}", to_install.len()).green()
            );
        }
        if !to_upgrade.is_empty() {
            println!(
                "{}",
                format!("Packages to upgrade: {}", to_upgrade.len()).blue()
            );
        }
        if !to_downgrade.is_empty() {
            println!(
                "{}",
                format!("Packages to downgrade: {}", to_downgrade.len()).yellow()
            );
        }
        if !flatpak_to_install.is_empty() {
            println!(
                "{}",
                format!("Flatpaks to install: {}", flatpak_to_install.len()).green()
            );
        }

        // Show package lists
        if !to_install.is_empty() {
            println!();
            println!("{}", "Packages to install:".green());
            for pkg in &to_install {
                println!("  {}", pkg);
            }
        }

        if !to_upgrade.is_empty() {
            println!();
            println!("{}", "Packages to upgrade:".blue());
            for pkg in &to_upgrade {
                println!("  {}", pkg);
            }
        }

        if !to_downgrade.is_empty() {
            println!();
            println!("{}", "Packages requiring downgrade:".yellow());
            for info in &to_downgrade {
                println!(
                    "  {}: {} -> {}",
                    info.package, info.current_version, info.target_version
                );
            }
        }

        if !flatpak_to_install.is_empty() {
            println!();
            println!("{}", "Flatpaks to install:".green());
            for pkg in &flatpak_to_install {
                println!("  {}", pkg);
            }
        }

        if !to_remove.is_empty() {
            println!();
            println!("{}", "Packages to remove:".yellow());
            for pkg in &to_remove {
                println!("  {}", pkg);
            }
        }

        if !flatpak_to_remove.is_empty() {
            println!();
            println!("{}", "Flatpaks to remove:".yellow());
            for pkg in &flatpak_to_remove {
                println!("  {}", pkg);
            }
        }

        // Check if nothing to do
        if to_install.is_empty()
            && to_upgrade.is_empty()
            && to_downgrade.is_empty()
            && to_remove.is_empty()
            && flatpak_to_install.is_empty()
            && flatpak_to_remove.is_empty()
        {
            println!();
            println!("{}", "System is already in sync!".green());
            return Ok(());
        }

        if dry_run {
            println!();
            println!("{}", "Dry run - no changes made".blue());
            return Ok(());
        }
    }

    // Handle downgrades interactively
    let selected_downgrades = if !to_downgrade.is_empty() && !json {
        handle_downgrade_selection(&to_downgrade, force)?
    } else {
        to_downgrade.clone()
    };

    // Confirm unless --force or --json
    if !force && !json {
        println!();
        print!("Apply these changes? [y/N] ");
        io::stdout().flush()?;

        let mut input = String::new();
        io::stdin().read_line(&mut input)?;

        if !input.trim().eq_ignore_ascii_case("y") {
            println!("{}", "Cancelled".yellow());
            return Ok(());
        }
    }

    // Create backup unless --no-backup
    if !no_backup && !json {
        let result = create_backup("dcli sync autobackup");

        if result.is_ok() {
            println!("{}", "✓ Backup created successfully".green());
        } else {
            println!("{}", "⚠ Warning: Failed to create backup".yellow());
            println!("{}", "  Continuing without backup...".yellow());
        }
    }

    // Execute sync operations
    execute_sync(
        paths,
        &to_install,
        &to_upgrade,
        &selected_downgrades,
        &to_remove,
        &flatpak_to_install,
        &flatpak_to_remove,
        json,
    )?;

    // Run post-install hooks
    if !no_hooks {
        run_post_install_hooks(paths, &config, json)?;
    }

    // Update state file
    let state_spinner = if !json {
        let spinner = crate::progress::create_spinner("Updating package state...");
        spinner.enable_steady_tick(std::time::Duration::from_millis(100));
        Some(spinner)
    } else {
        None
    };

    if let Err(e) = update_state_file(paths, &declared) {
        if let Some(spinner) = state_spinner {
            spinner.finish_and_clear();
        }
        eprintln!("Error updating state file: {}", e);
        return Err(e);
    }

    if let Some(spinner) = state_spinner {
        spinner.finish_and_clear();
    }

    if !json {
        println!();
        println!("{}", "Sync complete!".green());
    }

    Ok(())
}

fn handle_downgrade_selection(
    downgrades: &[DowngradeInfo],
    force: bool,
) -> Result<Vec<DowngradeInfo>> {
    println!();
    println!("{}", "⚠ Downgrade Confirmation".yellow());
    println!("The following packages need to be downgraded to meet version constraints:");
    println!();

    for (i, info) in downgrades.iter().enumerate() {
        println!(
            "  [{}] {}: {} → {}",
            i + 1,
            info.package,
            info.current_version,
            info.target_version
        );
    }

    if force {
        return Ok(downgrades.to_vec());
    }

    println!();
    println!("Select packages to downgrade:");
    println!("  [a] All packages");
    println!("  [n] None (skip downgrades)");
    println!("  [1,2,3] Specific packages (comma-separated)");
    print!("Choice: ");
    io::stdout().flush()?;

    let mut input = String::new();
    io::stdin().read_line(&mut input)?;

    let choice = input.trim();

    match choice.to_lowercase().as_str() {
        "a" => Ok(downgrades.to_vec()),
        "n" => {
            println!("{}", "Skipping all downgrades".yellow());
            Ok(Vec::new())
        }
        _ => {
            let mut selected = Vec::new();
            for num_str in choice.split(',') {
                if let Ok(num) = num_str.trim().parse::<usize>() {
                    if num > 0 && num <= downgrades.len() {
                        selected.push(downgrades[num - 1].clone());
                    }
                }
            }
            Ok(selected)
        }
    }
}

fn execute_sync(
    _paths: &ConfigPaths,
    to_install: &[String],
    to_upgrade: &[String],
    to_downgrade: &[DowngradeInfo],
    to_remove: &[String],
    flatpak_to_install: &[String],
    flatpak_to_remove: &[String],
    json: bool,
) -> Result<()> {
    // Process downgrades first
    if !to_downgrade.is_empty() {
        if !json {
            println!();
            println!("{}", "Processing downgrades...".blue());
        }

        for info in to_downgrade {
            if !json {
                println!(
                    "{} Downgrading {} to {}...",
                    "→".blue(),
                    info.package,
                    info.target_version
                );
            }

            // Try to downgrade using pacman
            // First, try local cache
            if let Ok(cache_file) = find_in_cache(&info.package, &info.target_version) {
                if !json {
                    println!("  Using cached package: {}", cache_file);
                }
                execute_command(
                    "sudo",
                    &["pacman", "-U", "--noconfirm", &cache_file],
                    json,
                    false,
                )?;
            } else {
                // Try Arch Archive
                let archive_url = build_archive_url(&info.package, &info.target_version);
                if !json {
                    println!("  Downloading from Arch Archive...");
                }
                execute_command(
                    "sudo",
                    &["pacman", "-U", "--noconfirm", &archive_url],
                    json,
                    false,
                )?;
            }

            if !json {
                println!("  {} Downgraded successfully", "✓".green());
            }
        }
    }

    // Install and upgrade packages
    let mut all_installs = to_install.to_vec();
    all_installs.extend(to_upgrade.iter().cloned());

    if !all_installs.is_empty() {
        if !json {
            println!();

            let aur_helper = find_aur_helper()?;
            let mut install_args = vec!["-S"];
            let package_refs: Vec<&str> = all_installs.iter().map(|s| s.as_str()).collect();
            install_args.extend(package_refs);

            execute_command(&aur_helper, &install_args, json, false)?;

            println!();
            println!("{}", "✓ Packages synced successfully".green());
        } else {
            let aur_helper = find_aur_helper()?;
            let mut install_args = vec!["--noconfirm", "-S"];
            let package_refs: Vec<&str> = all_installs.iter().map(|s| s.as_str()).collect();
            install_args.extend(package_refs);

            execute_command(&aur_helper, &install_args, json, false)?;
        }
    }

    // Install flatpaks
    if !flatpak_to_install.is_empty() {
        if !json {
            println!();
            println!(
                "{}",
                format!("Installing {} flatpaks...", flatpak_to_install.len()).blue()
            );
        }

        for pkg in flatpak_to_install {
            execute_command("flatpak", &["install", "-y", pkg], json, false)?;
        }

        if !json {
            println!("{}", "✓ Flatpaks installed successfully".green());
        }
    }

    // Remove packages
    if !to_remove.is_empty() {
        if !json {
            println!();
            println!("{}", "Removing packages...".blue());
        }

        let mut remove_args: Vec<&str> = vec!["pacman", "-Rs", "--noconfirm"];
        remove_args.extend(to_remove.iter().map(|s| s.as_str()));

        execute_command("sudo", &remove_args, json, false)?;

        if !json {
            println!("{}", "✓ Packages removed successfully".green());
        }
    }

    // Remove flatpaks
    if !flatpak_to_remove.is_empty() {
        if !json {
            println!();
            println!("{}", "Removing flatpaks...".blue());
        }

        for pkg in flatpak_to_remove {
            execute_command("flatpak", &["uninstall", "-y", pkg], json, false)?;
        }

        if !json {
            println!("{}", "✓ Flatpaks removed successfully".green());
        }
    }

    Ok(())
}

fn run_post_install_hooks(
    paths: &ConfigPaths,
    config: &crate::config::Config,
    json: bool,
) -> Result<()> {
    use crate::config::load_module;

    let mut hooks_to_run = Vec::new();
    let mut skipped_count = 0;

    // First pass: check which hooks need to run
    for module_name in &config.enabled_modules {
        // Load the module to get hook info and resolve paths correctly
        let modules_dir = paths.modules_dir();
        let module_file = modules_dir.join(format!("{}.yaml", module_name));
        let module_dir = modules_dir.join(module_name);

        let module_path = if module_dir.exists() && module_dir.join("module.yaml").exists() {
            module_dir
        } else if module_file.exists() {
            module_file
        } else {
            continue;
        };

        let module = match load_module(&module_path) {
            Ok(m) => m,
            Err(_) => continue,
        };

        if let Some(hook_script) = module.post_install_hook() {
            // Resolve hook path relative to module root (for directory modules)
            // or relative to config dir (for legacy modules)
            let hook_path = if std::path::Path::new(hook_script).is_absolute() {
                std::path::PathBuf::from(hook_script)
            } else if module.is_directory() {
                // For directory modules, resolve relative to module directory
                module.root_dir().join(hook_script)
            } else {
                // For legacy modules, resolve relative to config directory
                paths.config_dir.join(hook_script)
            };

            // Skip if path doesn't exist or is a directory
            if !hook_path.exists() || hook_path.is_dir() {
                continue;
            }

            // Check if hook has been executed
            if check_hook_executed(paths, module_name, &hook_path)? {
                skipped_count += 1;
            } else {
                hooks_to_run.push((module_name.clone(), hook_path));
            }
        }
    }

    // Show summary of skipped hooks
    if !json && skipped_count > 0 {
        println!();
        println!(
            "{} {} post-install hook{} already completed",
            "✓".green(),
            skipped_count,
            if skipped_count == 1 { "" } else { "s" }
        );
    }

    // Run hooks that need execution
    for (module_name, hook_path) in hooks_to_run {
        if !json {
            println!();
            println!(
                "{}",
                format!("Running post-install hook for '{}'...", module_name).blue()
            );
        }

        execute_command("sudo", &["bash", hook_path.to_str().unwrap()], json, false)?;

        mark_hook_executed(paths, &module_name, &hook_path)?;

        if !json {
            println!("{}", "Post-install hook completed successfully".green());
        }
    }

    Ok(())
}

// Helper functions

fn compare_versions(v1: &str, v2: &str) -> Result<i32> {
    let output = std::process::Command::new("vercmp")
        .arg(v1)
        .arg(v2)
        .output()
        .context("Failed to run vercmp")?;

    if !output.status.success() {
        anyhow::bail!("vercmp failed");
    }

    let result = String::from_utf8_lossy(&output.stdout);
    result
        .trim()
        .parse::<i32>()
        .context("Failed to parse vercmp output")
}

fn find_in_cache(package: &str, version: &str) -> Result<String> {
    // Look for package in /var/cache/pacman/pkg/
    let cache_dir = std::path::Path::new("/var/cache/pacman/pkg");

    // Pattern: packagename-version-*.pkg.tar.*
    let pattern = format!("{}-{}-*.pkg.tar.*", package, version);

    for entry in std::fs::read_dir(cache_dir)? {
        let entry = entry?;
        let filename = entry.file_name();
        let filename_str = filename.to_string_lossy();

        if glob_match(&pattern, &filename_str) {
            return Ok(entry.path().to_string_lossy().to_string());
        }
    }

    anyhow::bail!("Package not found in cache")
}

fn glob_match(pattern: &str, text: &str) -> bool {
    // Simple glob matching
    let re_pattern = pattern.replace(".", "\\.").replace("*", ".*");

    if let Ok(re) = regex::Regex::new(&format!("^{}$", re_pattern)) {
        re.is_match(text)
    } else {
        false
    }
}

fn build_archive_url(package: &str, version: &str) -> String {
    // Arch Archive URL format
    format!(
        "https://archive.archlinux.org/packages/{}/{}/{}-{}-x86_64.pkg.tar.zst",
        &package[0..1],
        package,
        package,
        version
    )
}

fn find_aur_helper() -> Result<String> {
    if which::which("paru").is_ok() {
        Ok("paru".to_string())
    } else if which::which("yay").is_ok() {
        Ok("yay".to_string())
    } else {
        anyhow::bail!("No AUR helper found (paru or yay required)")
    }
}

fn execute_command(program: &str, args: &[&str], json: bool, suppress_output: bool) -> Result<()> {
    let mut cmd = std::process::Command::new(program);
    cmd.args(args);

    if json || suppress_output {
        // Suppress output in JSON mode or when showing progress bars
        cmd.stdout(std::process::Stdio::null());
        cmd.stderr(std::process::Stdio::null());
    } else {
        // In interactive mode, inherit stdin/stdout/stderr to allow user interaction
        cmd.stdin(std::process::Stdio::inherit());
        cmd.stdout(std::process::Stdio::inherit());
        cmd.stderr(std::process::Stdio::inherit());
    }

    let status = cmd
        .status()
        .context(format!("Failed to execute {}", program))?;

    if !status.success() {
        anyhow::bail!("{} command failed", program);
    }

    Ok(())
}

fn create_backup(message: &str) -> Result<()> {
    // Check for timeshift or snapper
    if which::which("timeshift").is_ok() {
        let status = std::process::Command::new("sudo")
            .args(["timeshift", "--create", "--comments", message, "--scripted"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .context("Failed to run timeshift")?;

        if !status.success() {
            anyhow::bail!("Timeshift backup creation failed");
        }
    } else if which::which("snapper").is_ok() {
        let status = std::process::Command::new("sudo")
            .args(["snapper", "create", "--description", message])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .context("Failed to run snapper")?;

        if !status.success() {
            anyhow::bail!("Snapper snapshot creation failed");
        }
    } else {
        anyhow::bail!("No backup tool found (timeshift/snapper)");
    }

    Ok(())
}

#[derive(Debug)]
#[allow(dead_code)]
struct StatePackage {
    name: String,
    version: Option<String>,
    pkg_type: Option<String>,
}

#[derive(Debug)]
struct StateFile {
    packages: Vec<StatePackage>,
}

fn load_state_file(paths: &ConfigPaths) -> Result<StateFile> {
    use serde_yaml::Value;

    let content =
        std::fs::read_to_string(&paths.state_file).context("Failed to read state file")?;

    let yaml: Value = serde_yaml::from_str(&content).context("Failed to parse state file")?;

    let mut packages = Vec::new();

    if let Some(pkgs) = yaml.get("packages").and_then(|v| v.as_sequence()) {
        for pkg in pkgs {
            if let Some(pkg_map) = pkg.as_mapping() {
                let name = pkg_map
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();

                let version = pkg_map
                    .get("version")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());

                let pkg_type = pkg_map
                    .get("type")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());

                if !name.is_empty() {
                    packages.push(StatePackage {
                        name,
                        version,
                        pkg_type,
                    });
                }
            }
        }
    }

    Ok(StateFile { packages })
}

fn update_state_file(paths: &ConfigPaths, declared: &[Package]) -> Result<()> {
    use chrono::Utc;
    use std::io::Write as _;

    // Ensure state directory exists
    std::fs::create_dir_all(&paths.state_dir).context(format!(
        "Failed to create state directory: {:?}",
        paths.state_dir
    ))?;

    let mut file = std::fs::File::create(&paths.state_file).context(format!(
        "Failed to create state file: {:?}",
        paths.state_file
    ))?;

    writeln!(
        file,
        "# Auto-generated state file - tracks dcli-managed packages"
    )?;
    writeln!(file, "# Generated: {}", Utc::now().to_rfc3339())?;
    writeln!(file)?;
    writeln!(file, "packages:")?;

    for pkg in declared {
        writeln!(file, "  - name: {}", pkg.name)?;

        // Get current version (don't fail if we can't get it)
        let version = if pkg.package_type == PackageType::Flatpak {
            get_flatpak_version(&pkg.name).unwrap_or(None)
        } else {
            get_package_version(&pkg.name).unwrap_or(None)
        };

        if let Some(ver) = version {
            writeln!(file, "    version: \"{}\"", ver)?;
        }

        let type_str = match pkg.package_type {
            PackageType::Flatpak => "flatpak",
            PackageType::Pacman => "pacman",
        };
        writeln!(file, "    type: {}", type_str)?;
    }

    Ok(())
}

fn get_package_version(package: &str) -> Result<Option<String>> {
    let output = std::process::Command::new("pacman")
        .args(["-Q", package])
        .output();

    match output {
        Ok(out) if out.status.success() => {
            let result = String::from_utf8_lossy(&out.stdout);
            let parts: Vec<&str> = result.trim().split_whitespace().collect();
            if parts.len() >= 2 {
                Ok(Some(parts[1].to_string()))
            } else {
                Ok(None)
            }
        }
        _ => Ok(None),
    }
}

fn get_flatpak_version(package: &str) -> Result<Option<String>> {
    let output = std::process::Command::new("flatpak")
        .args(["info", package])
        .output();

    match output {
        Ok(out) if out.status.success() => {
            let result = String::from_utf8_lossy(&out.stdout);
            for line in result.lines() {
                if line.starts_with("Version:") {
                    if let Some(ver) = line.split(':').nth(1) {
                        return Ok(Some(ver.trim().to_string()));
                    }
                }
            }
            Ok(None)
        }
        _ => Ok(None),
    }
}

fn check_hook_executed(
    paths: &ConfigPaths,
    module: &str,
    hook_path: &std::path::PathBuf,
) -> Result<bool> {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    if !paths.hooks_state_file.exists() {
        return Ok(false);
    }

    let content = std::fs::read_to_string(&paths.hooks_state_file)?;
    let yaml: serde_yaml::Value = serde_yaml::from_str(&content)?;

    // Get current hash of script
    let script_content = std::fs::read_to_string(hook_path)?;
    let mut hasher = DefaultHasher::new();
    script_content.hash(&mut hasher);
    let current_hash = hasher.finish().to_string();

    // Check stored hash
    if let Some(hooks) = yaml.get("hooks").and_then(|v| v.as_sequence()) {
        for hook in hooks {
            if let Some(hook_map) = hook.as_mapping() {
                let stored_module = hook_map
                    .get("module")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");

                if stored_module == module {
                    let stored_hash = hook_map
                        .get("script_hash")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");

                    return Ok(stored_hash == current_hash);
                }
            }
        }
    }

    Ok(false)
}

fn mark_hook_executed(
    paths: &ConfigPaths,
    module: &str,
    hook_path: &std::path::PathBuf,
) -> Result<()> {
    use chrono::Utc;
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    // Get hash of script
    let script_content = std::fs::read_to_string(hook_path)?;
    let mut hasher = DefaultHasher::new();
    script_content.hash(&mut hasher);
    let script_hash = hasher.finish().to_string();

    let timestamp = Utc::now().to_rfc3339();

    // Initialize or load hooks state file
    let mut yaml: serde_yaml::Value = if paths.hooks_state_file.exists() {
        let content = std::fs::read_to_string(&paths.hooks_state_file)?;
        serde_yaml::from_str(&content)?
    } else {
        serde_yaml::from_str("hooks: []")?
    };

    // Remove existing entry for this module
    if let Some(hooks) = yaml.get_mut("hooks").and_then(|v| v.as_sequence_mut()) {
        hooks.retain(|hook| {
            hook.get("module")
                .and_then(|v| v.as_str())
                .map(|m| m != module)
                .unwrap_or(true)
        });

        // Add new entry
        let new_hook = serde_yaml::to_value(&serde_json::json!({
            "module": module,
            "script": hook_path.to_string_lossy().to_string(),
            "script_hash": script_hash,
            "executed_at": timestamp,
        }))?;

        hooks.push(new_hook);
    }

    // Write back to file
    std::fs::create_dir_all(paths.state_dir.as_path())?;
    let content = serde_yaml::to_string(&yaml)?;
    std::fs::write(&paths.hooks_state_file, content)?;

    Ok(())
}

/// Run pre-flight validation before sync (similar to NixOS rebuild)
fn run_preflight_validation(paths: &ConfigPaths, json: bool) -> Result<usize> {
    use crate::config::{load_module, validate_module};
    use walkdir::WalkDir;

    let mut total_errors = 0;
    let mut total_warnings = 0;

    // Load config to get enabled modules
    let config = match load_config(paths) {
        Ok(c) => c,
        Err(e) => {
            if !json {
                println!("  {} Failed to load config: {}", "✗".red(), e);
            }
            return Ok(1); // Return 1 error
        }
    };

    // Validate each enabled module
    for module_name in &config.enabled_modules {
        let modules_dir = paths.modules_dir();

        // Try to find the module (file or directory)
        let module_path = if module_name.contains('/') {
            // Full path like "window-managers/hyprland"
            let file_path = modules_dir.join(format!("{}.yaml", module_name));
            let dir_path = modules_dir.join(module_name);

            if file_path.exists() {
                file_path
            } else if dir_path.exists() {
                dir_path
            } else {
                if !json {
                    println!("  {} Module not found: {}", "✗".red(), module_name);
                }
                total_errors += 1;
                continue;
            }
        } else {
            // Short name - search for it
            let mut found = None;

            // First try direct file
            let direct_file = modules_dir.join(format!("{}.yaml", module_name));
            if direct_file.exists() {
                found = Some(direct_file);
            } else {
                // Try direct directory
                let direct_dir = modules_dir.join(module_name);
                if direct_dir.exists() && direct_dir.is_dir() {
                    found = Some(direct_dir);
                } else {
                    // Search subdirectories
                    for entry in WalkDir::new(&modules_dir)
                        .max_depth(3)
                        .into_iter()
                        .filter_map(|e| e.ok())
                    {
                        let path = entry.path();
                        if path.is_file()
                            && path.file_stem().and_then(|s| s.to_str()) == Some(module_name)
                            && path.extension().map(|s| s == "yaml").unwrap_or(false)
                        {
                            found = Some(path.to_path_buf());
                            break;
                        } else if path.is_dir()
                            && path.file_name().and_then(|s| s.to_str()) == Some(module_name)
                        {
                            found = Some(path.to_path_buf());
                            break;
                        }
                    }
                }
            }

            if let Some(p) = found {
                p
            } else {
                if !json {
                    println!("  {} Module not found: {}", "✗".red(), module_name);
                }
                total_errors += 1;
                continue;
            }
        };

        // Load and validate the module
        match load_module(&module_path) {
            Ok(module) => {
                let validation = validate_module(&module, module_name);

                if !validation.is_clean() {
                    if !json {
                        // Print module name
                        if module.is_directory() {
                            println!("  {} Module '{}' (directory):", "→".blue(), module_name);
                        } else {
                            println!("  {} Module '{}' (legacy):", "→".blue(), module_name);
                        }

                        // Print errors
                        for error in &validation.errors {
                            println!("    {} {}", "✗".red(), error);
                        }

                        // Print warnings
                        for warning in &validation.warnings {
                            println!("    {} {}", "⚠".yellow(), warning);
                        }
                    }

                    total_errors += validation.errors.len();
                    total_warnings += validation.warnings.len();
                }
            }
            Err(e) => {
                if !json {
                    println!(
                        "  {} Failed to load module '{}': {}",
                        "✗".red(),
                        module_name,
                        e
                    );
                }
                total_errors += 1;
            }
        }
    }

    if !json && total_warnings > 0 && total_errors == 0 {
        println!();
        println!("  {} {} warning(s) found", "⚠".yellow(), total_warnings);
    }

    Ok(total_errors)
}
