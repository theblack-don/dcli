pub mod eval;
pub mod system_facts;
pub mod types;

use anyhow::{Context, Result};
use std::path::Path;

use crate::config::{
    Config, DynamicModule, ModuleManifest, ModuleStructure, PackageEntry, PackageType,
};

use eval::{
    check_nix_installed, detect_pointer_nix_config, evaluate_nix_file_to_json, parse_nix_config,
    parse_nix_module, validate_nix_with_eval,
};
use system_facts::SystemFacts;
use types::{NixModule, NixModuleRaw, NixValidationResult};

pub fn load_nix_config(path: &Path) -> Result<Config> {
    let facts = SystemFacts::collect();
    let value = evaluate_nix_file_to_json(path, &facts)
        .with_context(|| format!("Failed to evaluate Nix config: {:?}", path))?;
    let raw: types::NixConfigRaw = parse_nix_config(value)
        .with_context(|| format!("Failed to parse Nix config JSON from {:?}", path))?;
    Ok(raw.to_config())
}

pub fn load_nix_module(path: &Path) -> Result<NixModule> {
    let facts = SystemFacts::collect();
    let value = evaluate_nix_file_to_json(path, &facts)
        .with_context(|| format!("Failed to evaluate Nix module: {:?}", path))?;
    let raw: NixModuleRaw = parse_nix_module(value)
        .with_context(|| format!("Failed to parse Nix module JSON from {:?}", path))?;
    Ok(raw.to_nix_module(path.to_path_buf()))
}

pub fn load_nix_module_as_module_structure(path: &Path) -> Result<ModuleStructure> {
    let nix_module = load_nix_module(path)?;

    Ok(ModuleStructure::Nix(DynamicModule {
        path: nix_module.path,
        description: nix_module.description,
        packages: nix_module.packages,
        nix_gui_packages: nix_module.nix_gui_packages,
        nix_wrapped_packages: nix_module.nix_wrapped_packages,
        nix_flakes: nix_module.nix_flakes,
        nixos: nix_module.nixos,
        deb_packages: nix_module.deb_packages,
        copr_repos: nix_module.copr_repos,
        services: nix_module.services,
        conflicts: nix_module.conflicts,
        pre_install_hook: nix_module.pre_install_hook,
        post_install_hook: nix_module.post_install_hook,
        hook_behavior: nix_module.hook_behavior,
        pre_hook_behavior: nix_module.pre_hook_behavior,
        post_hook_behavior: nix_module.post_hook_behavior,
        post_disable_hook: nix_module.post_disable_hook,
        post_disable_behavior: nix_module.post_disable_behavior,
        run_hooks_as_user: nix_module.run_hooks_as_user,
        metadata: nix_module.metadata,
        author: nix_module.author,
        version: nix_module.version,
        category: nix_module.category,
        tags: nix_module.tags,
        license: nix_module.license,
        upstream_url: nix_module.upstream_url,
    }))
}

pub fn load_nix_directory_module(
    path: &Path,
) -> Result<(ModuleManifest, Vec<PackageEntry>, Vec<String>)> {
    let facts = SystemFacts::collect();
    let value = evaluate_nix_file_to_json(path, &facts)
        .with_context(|| format!("Failed to evaluate Nix directory module: {:?}", path))?;
    let raw: NixModuleRaw = parse_nix_module(value)
        .with_context(|| format!("Failed to parse Nix module JSON from {:?}", path))?;

    let manifest = raw.clone().to_module_manifest();

    let mut packages: Vec<PackageEntry> = raw.packages.iter().map(|e| e.to_package_entry()).collect();
    for fp in &raw.flatpak_packages {
        packages.push(fp.to_package_entry());
    }
    for np in &raw.nix_packages {
        // Extract the attribute name from store paths if needed
        let name = crate::nix_eval::types::extract_name_from_store_path(np);
        packages.push(PackageEntry::with_type(name, PackageType::Nix));
    }
    for gp in &raw.nix_gui_packages {
        // GUI packages install like other nix packages
        packages.push(PackageEntry::with_type(gp.install_reference(), PackageType::Nix));
    }
    for gp in &raw.nix_wrapped_packages {
        // Wrapped GUI packages install the same way
        packages.push(PackageEntry::with_type(gp.install_reference(), PackageType::Nix));
    }

    Ok((manifest, packages, raw.deb_packages))
}

#[allow(dead_code)]
pub fn validate_nix_module(path: &Path) -> Result<()> {
    let facts = SystemFacts::collect();
    let result = validate_nix_with_eval(path, &facts);
    if !result.valid {
        let errors: Vec<String> = result.errors.iter().map(|e| e.to_string()).collect();
        anyhow::bail!("{}", errors.join("\n"));
    }
    Ok(())
}

pub fn validate_nix_module_detailed(path: &Path) -> NixValidationResult {
    let facts = SystemFacts::collect();
    validate_nix_with_eval(path, &facts)
}

pub fn is_nix_installed() -> bool {
    check_nix_installed().is_ok()
}

pub fn detect_pointer_nix_config_file(path: &Path) -> Result<Option<String>> {
    let facts = SystemFacts::collect();
    detect_pointer_nix_config(path, &facts)
}

pub fn generate_config_nix(hostname: &str, package_manager: &str) -> String {
    format!(
        r#"{{ system, pkgs }}:

{{
  host = "{hostname}";

  # packages managed by native package manager ({package_manager})
  packages = [
    # "vim"
    # "git"
    # "htop"
  ];

  # flatpak packages (installed via flatpak)
  flatpak_packages = [
    # "com.spotify.Client"
    # "org.mozilla.firefox"
  ];

  # nix packages (installed via nix profile — standalone, no home-manager)
  nix_packages = [
    # "ripgrep"
    # "fd"
    # "bat"
    # "helium#default"   # package from a named flake input
  ];

  # Named flake inputs referenced by nix_packages as "<input>#<attr>".
  # nix_flakes = {{
  #   helium = {{
  #     url = "github:amaanq/helium-flake";
  #     # rev = "0123456789abcdef0123456789abcdef01234567";
  #     follows = {{ nixpkgs = "nixpkgs"; }};
  #   }};
  # }};

  # GUI nix packages (installed via nix profile; nix graphics stack)
  nix_gui_packages = [
    # "goverlay"
    # {{ name = "some-app"; wrapper = true; }}
  ];

  # GUI nix packages wrapped to use the host GPU libraries (nixGL-style)
  nix_wrapped_packages = [
    # "ghostty"
  ];

  enabled_modules = [
    # "base"
    # "hardware"
  ];

  # Conditional packages based on system facts
  # packages = if system.hardware.has_nvidia then [ "nvidia-driver" ] else [];

  # Backup configuration
  config_backups = {{
    enabled = true;
    max_backups = 5;
  }};

  # System backup configuration (timeshift/snapper)
  # system_backups = {{
  #   enabled = true;
  #   backup_on_sync = true;
  #   backup_on_update = false;
  #   tool = "timeshift";
  #   snapper_config = "root";
  #   max_backups = 5;
  # }};

  # Nix configuration
  nix = {{
    enabled = false;
    home_manager_enabled = false;
    flake_enabled = false;
  }};

  # NVIDIA driver protection (optional - Fedora/dnf only)
  # Checks that the kernel and NVIDIA driver are in sync before updating, builds
  # missing kernel modules after the update and notifies when the build finishes.
  # nvidia = {{
  #   enabled = true;         # Enable the checks during 'dcli update'
  #   driver = "auto";        # auto | akmod | kmod | dkms | proprietary
  #   check_updates = true;   # Report newer driver versions before updating
  #   notify = true;          # Desktop notification when a module build finishes
  #   # installer_path = "~/Downloads/NVIDIA-Linux-x86_64-*.run";  # Only for .run installs
  # }};
}}"#,
        hostname = hostname,
        package_manager = package_manager,
    )
}

pub fn generate_module_nix(name: &str) -> String {
    format!(
        r#"{{ system, pkgs }}:

{{
  description = "{name} module";

  packages = [
    # Add your packages here
  ];

  flatpak_packages = [
    # "com.example.App"
  ];

  nix_packages = [
    # "ripgrep"
    # "fd"
    # "bat"
    # "helium#default"   # package from a named flake input
  ];

  # Named flake inputs referenced by nix_packages as "<input>#<attr>".
  # nix_flakes = {{
  #   helium = {{
  #     url = "github:amaanq/helium-flake";
  #     # rev = "0123456789abcdef0123456789abcdef01234567";
  #     follows = {{ nixpkgs = "nixpkgs"; }};
  #   }};
  # }};

  # GUI nix packages (installed via nix profile; nix graphics stack)
  nix_gui_packages = [
    # "goverlay"
    # {{ name = "some-app"; wrapper = true; }}
  ];

  # GUI nix packages wrapped to use the host GPU libraries (nixGL-style)
  nix_wrapped_packages = [
    # "ghostty"
  ];

  # Conditional packages based on system facts
  # packages = if system.hardware.is_laptop then [ "tlp" ] else [];

  conflicts = [];

  # services = {{
  #   enabled = [ "example.service" ];
  #   disabled = [];
  #   scope = "system";
  # }};
}}"#,
        name = name,
    )
}

pub fn generate_pointer_config_nix(hostname: &str) -> String {
    format!(
        r#"{{ system, pkgs }}:

{{
  host = "{hostname}";
}}"#,
        hostname = hostname,
    )
}
