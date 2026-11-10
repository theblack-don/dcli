//! NixOS system-side integration.
//!
//! dcli never edits `/etc/nixos/configuration.nix`. Instead it generates a
//! NixOS module there:
//!
//! - `~/.config/dcli/nixos/dcli-inputs.nix` — `builtins.getFlake` bindings for
//!   flake inputs declared with `nixos_module = true` (pinned by `rev`).
//! - `~/.config/dcli/nixos/dcli-system.nix` — the module itself: imports the
//!   declared flake NixOS modules, adds `nixos.system_packages` to
//!   `environment.systemPackages`, and inlines each enabled module's raw
//!   `nixos.config` block.
//!
//! The user adds one line to configuration.nix:
//!
//! ```nix
//! imports = [ /home/<user>/.config/dcli/nixos/dcli-system.nix ];
//! ```

use anyhow::{Context, Result};
use colored::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::IsTerminal;
use std::path::Path;
use std::process::Command;

use crate::config::{Config, ConfigPaths, NixFlakeInput};

/// Check whether the current machine is NixOS.
pub fn is_nixos() -> bool {
    Path::new("/etc/NIXOS").exists() || which::which("nixos-rebuild").is_ok()
}

/// Fail with an actionable message when NixOS system management is not active.
pub fn ensure_enabled(config: &Config) -> Result<()> {
    if !is_nixos() {
        anyhow::bail!(
            "'dcli build' is only available on NixOS.\n  \
             This machine does not look like NixOS (/etc/NIXOS is missing)."
        );
    }
    if !config.nix.nixos_enabled {
        anyhow::bail!(
            "NixOS system management is not enabled in this host config.\n  \
             Set nix.nixos_enabled = true in the host file, then run 'dcli sync'."
        );
    }
    Ok(())
}

/// nixos-rebuild action exposed through `dcli build`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RebuildAction {
    Switch,
    Boot,
    Test,
    Build,
    DryBuild,
    Rollback,
    Update,
}

impl RebuildAction {
    fn args(self) -> Vec<&'static str> {
        match self {
            RebuildAction::Switch => vec!["switch"],
            RebuildAction::Boot => vec!["boot"],
            RebuildAction::Test => vec!["test"],
            RebuildAction::Build => vec!["build"],
            RebuildAction::DryBuild => vec!["dry-build"],
            RebuildAction::Rollback => vec!["switch", "--rollback"],
            RebuildAction::Update => vec!["switch", "--upgrade"],
        }
    }
}

/// Refresh sudo credentials and confirm that a later sudo call will not
/// prompt. Returns false when sudo is unavailable, authentication fails, or
/// sudo is configured to always prompt (for example `timestamp_timeout=0`).
fn sudo_credentials_ready() -> bool {
    let authenticated = Command::new("sudo")
        .arg("-v")
        .stdin(std::process::Stdio::inherit())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::inherit())
        .status()
        .map(|status| status.success())
        .unwrap_or(false);
    if !authenticated {
        return false;
    }

    Command::new("sudo")
        .args(["-n", "true"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

/// Run `sudo nixos-rebuild <action>`, piping through `nom` when available.
/// Sudo credentials are refreshed before nom starts so its redraw cannot hide
/// the password prompt.
pub fn rebuild(action: RebuildAction) -> Result<()> {
    if !is_nixos() {
        anyhow::bail!("nixos-rebuild is only available on NixOS");
    }

    let mut args = action.args();
    let mut use_nom = action != RebuildAction::Rollback
        && std::io::stdout().is_terminal()
        && which::which("nom").is_ok();

    // nom redraws the terminal while the pipeline starts. If sudo still needs
    // a password, that redraw can hide the prompt and make the build look like
    // it is running when it is actually blocked on authentication. Refresh the
    // timestamp before nom starts, and only use the pipeline when sudo will
    // not prompt again.
    if use_nom && !sudo_credentials_ready() {
        println!(
            "{} could not prepare sudo credentials; continuing without nom",
            "⚠".yellow()
        );
        use_nom = false;
    }

    if use_nom {
        args.extend(["--log-format", "internal-json", "-v"]);
    }

    println!();
    if use_nom {
        println!(
            "{} sudo nixos-rebuild {} | nom --json",
            "→".blue(),
            args.join(" ")
        );
    } else {
        println!(
            "{} sudo nixos-rebuild {}",
            "→".blue(),
            args.join(" ")
        );
    }

    let status = if use_nom {
        let pipeline = format!("sudo nixos-rebuild {} 2>&1 | nom --json", args.join(" "));
        Command::new("bash")
            .args(["-o", "pipefail", "-c"])
            .arg(&pipeline)
            .stdin(std::process::Stdio::inherit())
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit())
            .status()
            .with_context(|| format!("Failed to run sudo nixos-rebuild {}", args.join(" ")))?
    } else {
        Command::new("sudo")
            .arg("nixos-rebuild")
            .args(&args)
            .stdin(std::process::Stdio::inherit())
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit())
            .status()
            .with_context(|| format!("Failed to run sudo nixos-rebuild {}", args.join(" ")))?
    };

    if !status.success() {
        anyhow::bail!("nixos-rebuild {} failed", args.join(" "));
    }

    Ok(())
}

/// Flake inputs that should be visible to the generated system module.
pub fn collect_system_inputs(
    config: &Config,
    paths: &ConfigPaths,
) -> Result<BTreeMap<String, NixFlakeInput>> {
    let flakes = crate::nix::collect_nix_flakes(config, paths)?;
    let mut system_inputs = BTreeMap::new();

    for (name, input) in flakes {
        if !input.nixos_module {
            continue;
        }
        if !input.follows.is_empty() {
            anyhow::bail!(
                "nix_flakes.{} is a NixOS system module and cannot use 'follows'.\n  \
                 builtins.getFlake has no --override-input equivalent. Declare the \
                 input without follows, or use a flake URL that already pins its inputs.",
                name
            );
        }
        system_inputs.insert(name, input);
    }

    Ok(system_inputs)
}

/// Merged system-side configuration from the host and enabled modules.
#[derive(Debug, Clone, Default)]
pub struct SystemConfig {
    pub system_packages: Vec<String>,
    /// (module name, raw NixOS module text)
    pub config_blocks: Vec<(String, String)>,
}

/// Collect `nixos.system_packages` and `nixos.config` from the host and all
/// enabled modules. Package order is stable and deduplicated.
pub fn collect_system_config(config: &Config, paths: &ConfigPaths) -> Result<SystemConfig> {
    let mut merged = SystemConfig::default();

    for package in &config.nixos.system_packages {
        push_unique(&mut merged.system_packages, package);
    }
    if let Some(text) = config.nixos.config.as_deref() {
        if !text.trim().is_empty() {
            merged
                .config_blocks
                .push((config.host.clone(), text.to_string()));
        }
    }

    for module_name in &config.enabled_modules {
        let Some(module_path) = crate::package::find_module_path(&paths.modules_dir(), module_name)
        else {
            continue;
        };

        match crate::config::load_module(&module_path) {
            Ok(module) => {
                let Some(nixos) = module.nixos() else {
                    continue;
                };
                for package in &nixos.system_packages {
                    push_unique(&mut merged.system_packages, package);
                }
                if let Some(text) = nixos.config.as_deref() {
                    if !text.trim().is_empty() {
                        merged
                            .config_blocks
                            .push((module_name.clone(), text.to_string()));
                    }
                }
            }
            Err(e) => log::warn!(
                "Failed to load module '{}' while collecting NixOS config: {}",
                module_name,
                e
            ),
        }
    }

    // Packages added imperatively with `dcli install --system`.
    for package in load_extra_system_packages(paths) {
        push_unique(&mut merged.system_packages, &package);
    }

    Ok(merged)
}

fn push_unique(list: &mut Vec<String>, value: &str) {
    let value = value.trim();
    if value.is_empty() {
        return;
    }
    if !list.iter().any(|existing| existing == value) {
        list.push(value.to_string());
    }
}

/// Render `dcli-inputs.nix`.
pub fn render_inputs(inputs: &BTreeMap<String, NixFlakeInput>) -> String {
    let mut out = String::new();
    out.push_str("# GENERATED by dcli - do not edit manually.\n");
    out.push_str("# Flake inputs exposed to the NixOS system module as getFlake bindings.\n");
    out.push_str("{\n");
    for (name, input) in inputs {
        out.push_str(&format!(
            "  {} = builtins.getFlake \"{}\";\n",
            crate::nix::nix_attr_name(name),
            crate::nix::escape_nix_string(&input.resolved_url()),
        ));
    }
    out.push_str("}\n");
    out
}

/// Render `dcli-system.nix`.
pub fn render_system_module(
    inputs: &BTreeMap<String, NixFlakeInput>,
    system: &SystemConfig,
) -> String {
    let mut imports: Vec<String> = Vec::new();
    for name in inputs.keys() {
        imports.push(format!(
            "    dcliInputs.{}.nixosModules.default",
            crate::nix::nix_attr_name(name)
        ));
    }

    let mut out = String::new();
    out.push_str("# GENERATED by dcli - do not edit manually.\n");
    out.push_str("# NixOS module generated from the dcli host and enabled modules.\n");
    out.push_str("#\n");
    out.push_str("# Add this line to /etc/nixos/configuration.nix once:\n");
    out.push_str(&format!(
        "#   imports = [ {} ];\n",
        system_file_path_display()
    ));
    out.push_str("\n{ config, lib, pkgs, ... }:\n\nlet\n");
    out.push_str("  dcliInputs = import ./dcli-inputs.nix;\nin\n{\n");

    if !imports.is_empty() || !system.config_blocks.is_empty() {
        out.push_str("  imports = [\n");
        for import in &imports {
            out.push_str(import);
            out.push('\n');
        }
        for (module_name, text) in &system.config_blocks {
            out.push_str(&format!("    # ── dcli module: {} ──\n", module_name));
            out.push_str("    (\n");
            for line in text.trim_end().lines() {
                out.push_str("      ");
                out.push_str(line);
                out.push('\n');
            }
            out.push_str("    )\n");
        }
        out.push_str("  ];\n\n");
    }

    // getFlake requires the flakes experimental feature. This merges with any
    // feature list already configured in configuration.nix.
    if !imports.is_empty() {
        out.push_str(
            "  nix.settings.experimental-features = [ \"nix-command\" \"flakes\" ];\n\n",
        );
    }

    if !system.system_packages.is_empty() {
        out.push_str("  # System packages declared through dcli nixos.system_packages.\n");
        out.push_str("  environment.systemPackages = with pkgs; [\n");
        for package in &system.system_packages {
            out.push_str("    ");
            out.push_str(package);
            out.push('\n');
        }
        out.push_str("  ];\n\n");
    }

    out.push_str("}\n");
    out
}

fn system_file_path_display() -> String {
    let home = std::env::var("HOME").unwrap_or_else(|_| "$HOME".to_string());
    format!("{}/.config/dcli/nixos/dcli-system.nix", home.trim_end_matches('/'))
}

/// Result of regenerating the NixOS files.
#[derive(Debug, Clone, Default)]
pub struct WriteResult {
    pub changed: bool,
    pub system_packages: usize,
    pub config_blocks: usize,
    pub imports: usize,
}

/// Regenerate `dcli-inputs.nix` and `dcli-system.nix`.
/// Returns `changed = true` when either file differs from what was on disk.
pub fn write_files(paths: &ConfigPaths, config: &Config) -> Result<WriteResult> {
    if !config.nix.nixos_enabled {
        return Ok(WriteResult::default());
    }

    let inputs = collect_system_inputs(config, paths)?;
    let system = collect_system_config(config, paths)?;

    let inputs_text = render_inputs(&inputs);
    let system_text = render_system_module(&inputs, &system);

    std::fs::create_dir_all(paths.nixos_dir()).with_context(|| {
        format!(
            "Failed to create NixOS config directory: {}",
            paths.nixos_dir().display()
        )
    })?;

    let mut changed = write_if_changed(&paths.nixos_inputs_file(), &inputs_text)?;
    changed |= write_if_changed(&paths.nixos_system_file(), &system_text)?;

    // Parse-check both files so a syntax error in raw module config is caught
    // here instead of halfway through a system rebuild.
    parse_check(&paths.nixos_inputs_file())?;
    parse_check(&paths.nixos_system_file())?;

    Ok(WriteResult {
        changed,
        system_packages: system.system_packages.len(),
        config_blocks: system.config_blocks.len(),
        imports: system.config_blocks.len() + inputs.len(),
    })
}

fn write_if_changed(path: &Path, content: &str) -> Result<bool> {
    if path.exists() {
        if let Ok(existing) = std::fs::read_to_string(path) {
            if existing == content {
                return Ok(false);
            }
        }
    }
    std::fs::write(path, content)
        .with_context(|| format!("Failed to write {}", path.display()))?;
    Ok(true)
}

/// Parse a generated Nix file with `nix-instantiate --parse`. No evaluation
/// is performed, so `getFlake` inputs are not fetched.
pub fn parse_check(path: &Path) -> Result<()> {
    let Some(parser) = nix_instantiate_command() else {
        return Ok(());
    };

    let path_str = path.to_string_lossy().to_string();
    let output = Command::new(parser)
        .args(["--parse", path_str.as_str()])
        .output()
        .with_context(|| format!("Failed to run nix-instantiate for {}", path.display()))?;

    if !output.status.success() {
        anyhow::bail!(
            "Generated NixOS config failed to parse: {}\n{}",
            path.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(())
}

fn nix_instantiate_command() -> Option<String> {
    if which::which("nix-instantiate").is_ok() {
        return Some("nix-instantiate".to_string());
    }
    let fallback = Path::new("/nix/var/nix/profiles/default/bin/nix-instantiate");
    if fallback.exists() {
        return Some(fallback.to_string_lossy().to_string());
    }
    None
}

/// Show the NixOS integration status.
pub fn status(paths: &ConfigPaths, config: &Config) -> Result<()> {
    println!("{}", "=== NixOS Integration ===".blue().bold());
    println!();
    println!(
        "  NixOS detected:      {}",
        if is_nixos() { "yes".green().to_string() } else { "no".yellow().to_string() }
    );
    println!(
        "  nixos_enabled:       {}",
        if config.nix.nixos_enabled {
            "true".green().to_string()
        } else {
            "false".yellow().to_string()
        }
    );

    let system_file = paths.nixos_system_file();
    println!(
        "  System module:       {}",
        if system_file.exists() {
            system_file.display().to_string()
        } else {
            format!("{} (not generated yet)", system_file.display())
        }
    );

    if config.nix.nixos_enabled {
        let inputs = collect_system_inputs(config, paths)?;
        let system = collect_system_config(config, paths)?;
        println!("  System packages:     {}", system.system_packages.len());
        println!("  Raw module blocks:   {}", system.config_blocks.len());
        println!("  Flake imports:       {}", inputs.len());
        for (name, input) in &inputs {
            let pin = if let Some(rev) = input.rev.as_deref() {
                format!("rev {}", &rev[..rev.len().min(12)])
            } else if let Some(reference) = input.r#ref.as_deref() {
                format!("ref {}", reference)
            } else {
                "HEAD".to_string()
            };
            println!("    {} -> {} ({})", name.cyan(), input.url, pin);
        }

        if system_file.exists() {
            let expected = render_system_module(&inputs, &system);
            let current = std::fs::read_to_string(&system_file).unwrap_or_default();
            if current != expected {
                println!();
                println!(
                    "  {} generated system module is out of date - run 'dcli sync' or 'dcli build switch'",
                    "!".yellow()
                );
            }
        }
    }

    Ok(())
}

/// Check whether `/etc/nixos/configuration.nix` imports the generated module.
/// Returns a warning message when the file is readable but the import line is
/// missing (it may legitimately be missing before the user adds it).
pub fn configuration_import_warning(paths: &ConfigPaths) -> Option<String> {
    let configuration = Path::new("/etc/nixos/configuration.nix");
    let text = std::fs::read_to_string(configuration).ok()?;
    let system_file = paths.nixos_system_file();
    let needle = system_file.to_string_lossy().to_string();
    if text.contains(needle.as_str()) {
        None
    } else {
        Some(format!(
            "{} does not import the dcli module yet.\n  Add: imports = [ {} ];",
            configuration.display(),
            needle
        ))
    }
}

/// The `system-packages.yaml` file managed by `dcli install --system`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SystemPackagesFile {
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub system_packages: Vec<String>,
}

/// Load packages added with `dcli install --system`.
pub fn load_extra_system_packages(paths: &ConfigPaths) -> Vec<String> {
    let path = paths.nixos_system_packages_file();
    let Ok(content) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    match serde_yaml::from_str::<SystemPackagesFile>(&content) {
        Ok(file) => file.system_packages,
        Err(e) => {
            log::warn!("Failed to parse {}: {}", path.display(), e);
            Vec::new()
        }
    }
}

/// Add a package to the managed `system-packages.yaml` file.
pub fn add_extra_system_package(paths: &ConfigPaths, package: &str) -> Result<bool> {
    let mut file = load_system_packages_file(paths);
    if file.system_packages.iter().any(|p| p == package) {
        return Ok(false);
    }
    file.system_packages.push(package.to_string());
    write_system_packages_file(paths, &file)?;
    Ok(true)
}

/// Remove a package from the managed `system-packages.yaml` file.
pub fn remove_extra_system_package(paths: &ConfigPaths, package: &str) -> Result<bool> {
    let mut file = load_system_packages_file(paths);
    let before = file.system_packages.len();
    file.system_packages.retain(|p| p != package);
    if file.system_packages.len() == before {
        return Ok(false);
    }
    write_system_packages_file(paths, &file)?;
    Ok(true)
}

fn load_system_packages_file(paths: &ConfigPaths) -> SystemPackagesFile {
    let path = paths.nixos_system_packages_file();
    let Ok(content) = std::fs::read_to_string(&path) else {
        return SystemPackagesFile {
            description: "System packages added with dcli install --system".to_string(),
            system_packages: Vec::new(),
        };
    };
    let mut file = serde_yaml::from_str::<SystemPackagesFile>(&content).unwrap_or_default();
    if file.description.is_empty() {
        file.description = "System packages added with dcli install --system".to_string();
    }
    file
}

fn write_system_packages_file(paths: &ConfigPaths, file: &SystemPackagesFile) -> Result<()> {
    std::fs::create_dir_all(paths.nixos_dir())?;
    let yaml = serde_yaml::to_string(file)?;
    std::fs::write(paths.nixos_system_packages_file(), yaml).with_context(|| {
        format!(
            "Failed to write {}",
            paths.nixos_system_packages_file().display()
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_get_flake_bindings_with_pins() {
        let mut inputs = BTreeMap::new();
        inputs.insert(
            "kineticwe".to_string(),
            NixFlakeInput {
                url: "git+file:///home/don/Projects/kineticwe".to_string(),
                r#ref: None,
                rev: None,
                follows: BTreeMap::new(),
                nixos_module: true,
            },
        );
        inputs.insert(
            "greeter".to_string(),
            NixFlakeInput {
                url: "gitlab:theblackdon/noctalia-greeter-kwe".to_string(),
                r#ref: None,
                rev: Some("0123456789abcdef0123456789abcdef01234567".to_string()),
                follows: BTreeMap::new(),
                nixos_module: true,
            },
        );

        let rendered = render_inputs(&inputs);
        assert!(rendered.contains(
            "kineticwe = builtins.getFlake \"git+file:///home/don/Projects/kineticwe\";"
        ));
        assert!(rendered.contains(
            "greeter = builtins.getFlake \"gitlab:theblackdon/noctalia-greeter-kwe?rev=0123456789abcdef0123456789abcdef01234567\";"
        ));
    }
}
