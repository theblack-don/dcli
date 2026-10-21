//! NVIDIA driver update protection for Fedora (dnf) systems.
//!
//! Enabled through the `nvidia:` section of the host configuration. During
//! `dcli update`:
//!
//! 1. Before the upgrade, dcli verifies that the installed driver is in sync
//!    with the running kernel (and with any newer kernel that is already
//!    installed but not yet booted). Out-of-sync states are reported with the
//!    exact remediation command, and the user is prompted before continuing.
//! 2. After the upgrade, dcli builds the kernel modules for any installed
//!    kernel that is missing one (akmods, dkms or the NVIDIA `.run` installer)
//!    and sends a desktop notification when the compilation finishes.
//!
//! Supported driver setups:
//! - RPMFusion `akmod-nvidia` (akmods builds the module locally)
//! - Prebuilt `kmod-nvidia` RPMs (RPMFusion on RHEL/EL)
//! - DKMS packages, e.g. the NVIDIA network repo's `kmod-nvidia-open-dkms`
//! - The proprietary `.run` installer from nvidia.com

use anyhow::Result;
use colored::*;
use std::cmp::Ordering;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::config::{Config, NvidiaConfig, NvidiaDriverType, PackageManagerType};

/// NVIDIA's "latest driver" pointer. This is the file `nvidia-installer`
/// itself consults when checking for updates.
const NVIDIA_LATEST_TXT: &str = "https://download.nvidia.com/XFree86/Linux-x86_64/latest.txt";
const AKMODS_LOG: &str = "/var/log/akmods/akmods.log";

/// Where the NVIDIA kernel module comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriverKind {
    /// RPMFusion `akmod-nvidia` - akmods builds the module on this machine.
    Akmod,
    /// Prebuilt per-kernel `kmod-nvidia` RPMs (RPMFusion on EL).
    Kmod,
    /// DKMS-managed modules (NVIDIA network repo, etc).
    Dkms,
    /// The proprietary `.run` installer from nvidia.com.
    Proprietary,
}

impl DriverKind {
    fn label(self) -> &'static str {
        match self {
            DriverKind::Akmod => "akmod (RPMFusion)",
            DriverKind::Kmod => "kmod (prebuilt)",
            DriverKind::Dkms => "DKMS",
            DriverKind::Proprietary => "NVIDIA .run installer",
        }
    }
}

/// Detected NVIDIA driver installation.
#[derive(Debug, Clone)]
pub struct DriverInfo {
    pub kind: DriverKind,
    /// RPM package carrying the driver version, when there is one.
    pub package: Option<String>,
    /// Installed driver version (empty when it cannot be determined).
    pub version: String,
}

/// A problem found by the pre-update check.
struct Issue {
    message: String,
    fix: Option<String>,
}

// ---------------------------------------------------------------------------
// Detection
// ---------------------------------------------------------------------------

/// Pick the driver kind from installed RPM package names.
///
/// DKMS is checked first: after akmods has built a module, Fedora systems
/// have both `akmod-nvidia` and a locally built `kmod-nvidia-<kernel>`
/// package, and the akmod is what actually produces modules there.
pub fn classify_packages(packages: &[String]) -> Option<DriverKind> {
    if packages
        .iter()
        .any(|p| p.starts_with("kmod-nvidia") && p.ends_with("-dkms"))
    {
        return Some(DriverKind::Dkms);
    }
    if packages.iter().any(|p| p.starts_with("akmod-nvidia")) {
        return Some(DriverKind::Akmod);
    }
    if packages.iter().any(|p| p.starts_with("kmod-nvidia")) {
        return Some(DriverKind::Kmod);
    }
    None
}

/// Detect the installed NVIDIA driver, honouring an explicit `driver:` choice.
///
/// Returns `None` when no NVIDIA driver installation is found.
pub fn detect_driver(cfg: &NvidiaConfig) -> Result<Option<DriverInfo>> {
    let packages: Vec<String> = rpm_query("kmod-nvidia*")
        .into_iter()
        .chain(rpm_query("akmod-nvidia*"))
        .collect();

    let detected = classify_packages(&packages).or_else(|| {
        if which::which("nvidia-installer").is_ok() || which::which("nvidia-uninstall").is_ok() {
            Some(DriverKind::Proprietary)
        } else {
            None
        }
    });

    let kind = match cfg.driver {
        NvidiaDriverType::Auto => match detected {
            Some(kind) => kind,
            None => return Ok(None),
        },
        NvidiaDriverType::Akmod => DriverKind::Akmod,
        NvidiaDriverType::Kmod => DriverKind::Kmod,
        NvidiaDriverType::Dkms => DriverKind::Dkms,
        NvidiaDriverType::Proprietary => DriverKind::Proprietary,
    };

    Ok(Some(driver_info(kind, &packages)))
}

fn driver_info(kind: DriverKind, packages: &[String]) -> DriverInfo {
    let package = match kind {
        DriverKind::Akmod => find_package(packages, "akmod-nvidia", false),
        DriverKind::Dkms => find_package(packages, "kmod-nvidia", true),
        DriverKind::Kmod => find_package(packages, "kmod-nvidia", false),
        DriverKind::Proprietary => None,
    };
    let version = package
        .as_deref()
        .and_then(rpm_version)
        .or_else(|| match kind {
            DriverKind::Proprietary => proprietary_version(),
            _ => None,
        })
        .unwrap_or_default();
    DriverInfo {
        kind,
        package,
        version,
    }
}

/// Find a package by prefix, optionally requiring the `-dkms` suffix, with a
/// fallback to the bare meta package (e.g. `kmod-nvidia` itself).
fn find_package(packages: &[String], prefix: &str, require_dkms_suffix: bool) -> Option<String> {
    packages
        .iter()
        .find(|p| {
            p.starts_with(prefix)
                && p.ends_with("-dkms") == require_dkms_suffix
                && p.as_str() != prefix
        })
        .or_else(|| packages.iter().find(|p| p.as_str() == prefix))
        .cloned()
}

// ---------------------------------------------------------------------------
// System probing
// ---------------------------------------------------------------------------

fn rpm_query(pattern: &str) -> Vec<String> {
    let output = Command::new("rpm")
        .args(["-qa", "--qf", "%{NAME}\n", pattern])
        .output();
    match output {
        Ok(out) if out.status.success() => lines_of(&out.stdout),
        _ => Vec::new(),
    }
}

fn rpm_version(package: &str) -> Option<String> {
    let output = Command::new("rpm")
        .args(["-q", "--qf", "%{VERSION}", package])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if version.is_empty() {
        None
    } else {
        Some(version)
    }
}

fn lines_of(bytes: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(bytes)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

fn running_kernel() -> String {
    Command::new("uname")
        .arg("-r")
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .unwrap_or_default()
}

fn installed_kernels() -> Vec<String> {
    let output = Command::new("rpm")
        .args(["-q", "kernel", "--qf", "%{VERSION}-%{RELEASE}.%{ARCH}\n"])
        .output();
    match output {
        Ok(out) if out.status.success() => parse_kernel_list(&String::from_utf8_lossy(&out.stdout)),
        _ => Vec::new(),
    }
}

/// Parse the output of an `rpm -q kernel` query and sort oldest to newest.
pub fn parse_kernel_list(stdout: &str) -> Vec<String> {
    let mut kernels: Vec<String> = stdout
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect();
    kernels.sort_by_key(|kernel| kernel_sort_key(kernel));
    kernels
}

fn kernel_sort_key(kernel: &str) -> Vec<u64> {
    let (version, rest) = kernel.split_once('-').unwrap_or((kernel, ""));
    let mut key: Vec<u64> = version
        .split('.')
        .map(|part| part.parse::<u64>().unwrap_or(0))
        .collect();
    if let Some(release) = rest.split('.').next() {
        key.push(release.parse::<u64>().unwrap_or(0));
    }
    key
}

/// Version of the on-disk `nvidia` module built for a specific kernel.
fn module_version_for_kernel(kernel: &str) -> Option<String> {
    let output = Command::new("modinfo")
        .args(["-F", "version", "-k", kernel, "nvidia"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if version.is_empty() {
        None
    } else {
        Some(version)
    }
}

/// Version of the currently loaded module, if any.
fn loaded_module_version() -> Option<String> {
    if let Ok(text) = std::fs::read_to_string("/sys/module/nvidia/version") {
        let version = text.trim().to_string();
        if !version.is_empty() {
            return Some(version);
        }
    }
    let text = std::fs::read_to_string("/proc/driver/nvidia/version").ok()?;
    text.lines().next().and_then(parse_numeric_token)
}

/// Extract a `615.71.09`-style version token from a line of text.
pub fn parse_numeric_token(line: &str) -> Option<String> {
    line.split_whitespace()
        .find(|token| {
            token.matches('.').count() >= 2
                && token.chars().all(|c| c.is_ascii_digit() || c == '.')
        })
        .map(|token| token.trim_matches('.').to_string())
        .filter(|token| !token.is_empty())
}

fn proprietary_version() -> Option<String> {
    if let Ok(output) = Command::new("nvidia-installer").arg("--version").output() {
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            if let Some(version) = stdout.lines().next().and_then(parse_numeric_token) {
                return Some(version);
            }
        }
    }
    module_version_for_kernel(&running_kernel())
}

fn dkms_manages_nvidia() -> bool {
    Command::new("dkms")
        .arg("status")
        .output()
        .map(|output| {
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .any(|line| line.trim_start().starts_with("nvidia"))
        })
        .unwrap_or(false)
}

fn kernel_headers_present(kernel: &str) -> bool {
    Path::new(&format!("/usr/src/kernels/{}/Makefile", kernel)).exists()
        || Path::new(&format!("/usr/lib/modules/{}/build/Makefile", kernel)).exists()
}

// ---------------------------------------------------------------------------
// Version helpers
// ---------------------------------------------------------------------------

/// Compare two version strings (`615.78.08` vs `615.71.09`, epochs allowed).
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let a = version_segments(a);
    let b = version_segments(b);
    for index in 0..a.len().max(b.len()) {
        let left = a.get(index).copied().unwrap_or(0);
        let right = b.get(index).copied().unwrap_or(0);
        if left != right {
            return left.cmp(&right);
        }
    }
    Ordering::Equal
}

fn version_segments(version: &str) -> Vec<u64> {
    let version = version.rsplit(':').next().unwrap_or(version);
    version
        .split(|c: char| !c.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .map(|part| part.parse::<u64>().unwrap_or(0))
        .collect()
}

// ---------------------------------------------------------------------------
// Pre-update check
// ---------------------------------------------------------------------------

/// Run the pre-update NVIDIA driver/kernel sync check.
///
/// Does nothing unless the `nvidia` section is enabled on a dnf system.
pub fn pre_update_check(config: &Config) -> Result<()> {
    run_check(config, true, false)
}

/// Check NVIDIA driver/kernel sync without prompting to continue an update.
///
/// Explicit `dcli update --nvidia` forces the check even when the `nvidia`
/// section is disabled in the host config.
pub fn check_only(config: &Config) -> Result<()> {
    if !is_dnf(config) {
        println!();
        println!(
            "{}",
            "NVIDIA driver checks are only supported on Fedora/dnf systems.".yellow()
        );
        return Ok(());
    }

    run_check(config, false, true)
}

fn run_check(config: &Config, interactive: bool, force: bool) -> Result<()> {
    if (!config.nvidia.enabled && !force) || !is_dnf(config) {
        return Ok(());
    }

    let info = match detect_driver(&config.nvidia)? {
        Some(info) => info,
        None => {
            println!();
            println!(
                "{}",
                "  NVIDIA driver not detected - skipping driver checks".dimmed()
            );
            return Ok(());
        }
    };

    println!();
    println!("{}", "=== NVIDIA Driver Check ===".blue().bold());
    println!("  Driver: {} ({})", info.version.bold(), info.kind.label());
    println!("  Kernel: {}", running_kernel().dimmed());

    let issues = collect_issues(&info, config);
    if issues.is_empty() {
        println!("{}", "✓ Kernel and NVIDIA driver are in sync".green());
    } else {
        println!();
        for issue in &issues {
            println!("{} {}", "✗".red().bold(), issue.message);
            if let Some(fix) = &issue.fix {
                println!("    {}", format!("Fix: {}", fix).dimmed());
            }
        }
        println!();
        println!(
            "{}",
            "The system is not in a safe state for a kernel/driver update yet.".yellow()
        );
        if interactive && !prompt_continue() {
            anyhow::bail!(
                "Update aborted by the NVIDIA driver check (use 'dcli update --no-nvidia' to skip)"
            );
        }
    }

    if config.nvidia.check_updates {
        if let Some((version, source)) = check_available_driver(&info) {
            if compare_versions(&version, &info.version) == Ordering::Greater {
                println!();
                println!(
                    "  {} NVIDIA driver {} is available ({}) - installed: {}",
                    "→".blue(),
                    version.cyan().bold(),
                    source,
                    info.version
                );
            }
        }
    }

    Ok(())
}

fn collect_issues(info: &DriverInfo, config: &Config) -> Vec<Issue> {
    let mut issues = Vec::new();
    let running = running_kernel();
    if running.is_empty() {
        return issues;
    }

    let running_module = module_version_for_kernel(&running);
    match &running_module {
        None => issues.push(Issue {
            message: format!(
                "no NVIDIA kernel module is built for the running kernel ({})",
                running
            ),
            fix: Some(module_fix(info.kind, &running, config)),
        }),
        Some(module_version) => {
            if !info.version.is_empty() && compare_versions(module_version, &info.version) != Ordering::Equal {
                issues.push(Issue {
                    message: format!(
                        "the NVIDIA module for the running kernel ({}) does not match the installed driver {}",
                        module_version, info.version
                    ),
                    fix: Some(module_fix(info.kind, &running, config)),
                });
            }
        }
    }

    if let (Some(loaded), Some(on_disk)) = (loaded_module_version(), running_module) {
        if compare_versions(&loaded, &on_disk) != Ordering::Equal {
            issues.push(Issue {
                message: format!(
                    "the loaded module ({}) differs from the installed module ({}) - a reboot is pending",
                    loaded, on_disk
                ),
                fix: Some("reboot to load the updated driver before updating again".to_string()),
            });
        }
    }

    // A newer kernel that is already installed must also have a module,
    // otherwise the next reboot boots without a driver.
    if let Some(newest) = installed_kernels().last() {
        if newest != &running && !module_matches(newest, info) {
            let detail = match module_version_for_kernel(newest) {
                Some(version) => format!(
                    "the NVIDIA module for kernel {} ({}) does not match the installed driver {}",
                    newest, version, info.version
                ),
                None => format!(
                    "installed kernel {} has no NVIDIA module (the next reboot would boot without the driver)",
                    newest
                ),
            };
            issues.push(Issue {
                message: detail,
                fix: Some(module_fix(info.kind, newest, config)),
            });
        }
    }

    issues
}

fn module_fix(kind: DriverKind, kernel: &str, config: &Config) -> String {
    match kind {
        DriverKind::Akmod => format!("sudo akmods --force --kernels {}", kernel),
        DriverKind::Dkms => format!("sudo dkms autoinstall -k {}", kernel),
        DriverKind::Kmod => {
            "wait for RPM Fusion to publish the matching prebuilt module, then run 'sudo dnf upgrade'"
                .to_string()
        }
        DriverKind::Proprietary => match installer_display(config) {
            Some(path) => format!("sudo sh {} --silent --kernel-module-only", path),
            None => "reinstall the NVIDIA .run driver for this kernel".to_string(),
        },
    }
}

fn module_matches(kernel: &str, info: &DriverInfo) -> bool {
    match module_version_for_kernel(kernel) {
        Some(version) => {
            info.version.is_empty() || compare_versions(&version, &info.version) == Ordering::Equal
        }
        None => false,
    }
}

fn prompt_continue() -> bool {
    if !io::stdin().is_terminal() {
        println!(
            "{}",
            "  stdin is not a terminal; aborting (use --no-nvidia to skip the check)".yellow()
        );
        return false;
    }
    print!("Continue with update anyway? [y/N]: ");
    let _ = io::stdout().flush();
    let mut input = String::new();
    if io::stdin().read_line(&mut input).is_err() {
        return false;
    }
    matches!(input.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}

// ---------------------------------------------------------------------------
// Newer driver detection
// ---------------------------------------------------------------------------

fn check_available_driver(info: &DriverInfo) -> Option<(String, String)> {
    match info.kind {
        DriverKind::Proprietary => check_nvidia_site(),
        _ => info.package.as_deref().and_then(check_repo),
    }
}

fn check_repo(package: &str) -> Option<(String, String)> {
    // Refreshing metadata needs root; fall back to the cached copy.
    dnf_repoquery(package, true).or_else(|| dnf_repoquery(package, false))
}

fn dnf_repoquery(package: &str, refresh: bool) -> Option<(String, String)> {
    let mut command = Command::new("dnf");
    command.arg("repoquery");
    if refresh {
        command.arg("--refresh");
    }
    command.args([
        "--available",
        "--queryformat",
        "%{version}|%{repoid}",
        package,
    ]);
    let output = command.output().ok()?;
    if !output.status.success() {
        return None;
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut best: Option<(String, String)> = None;
    for line in stdout.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let mut parts = line.splitn(2, '|');
        let version = parts.next().unwrap_or_default().to_string();
        let repo = parts.next().unwrap_or_default().to_string();
        if version.is_empty() {
            continue;
        }
        let better = match &best {
            None => true,
            Some((current, _)) => {
                compare_versions(&version, current) == Ordering::Greater
            }
        };
        if better {
            best = Some((version, repo));
        }
    }
    best
}

fn check_nvidia_site() -> Option<(String, String)> {
    let output = Command::new("curl")
        .args(["-fsSL", "--max-time", "15", NVIDIA_LATEST_TXT])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    parse_latest_txt(&text).map(|version| (version, "NVIDIA download site".to_string()))
}

/// First token of the first line of NVIDIA's `latest.txt`.
pub fn parse_latest_txt(text: &str) -> Option<String> {
    text.lines()
        .next()?
        .split_whitespace()
        .next()
        .map(str::to_string)
        .filter(|token| !token.is_empty())
}

// ---------------------------------------------------------------------------
// Post-update module build
// ---------------------------------------------------------------------------

/// After the system upgrade, build NVIDIA kernel modules for any installed
/// kernel that is missing a matching module, then notify.
///
/// Does nothing unless the `nvidia` section is enabled on a dnf system.
pub fn post_update_sync(config: &Config) -> Result<()> {
    if !config.nvidia.enabled || !is_dnf(config) {
        return Ok(());
    }

    let info = match detect_driver(&config.nvidia)? {
        Some(info) => info,
        None => return Ok(()),
    };

    let kernels = installed_kernels();
    if kernels.is_empty() {
        return Ok(());
    }

    let pending: Vec<String> = kernels
        .into_iter()
        .filter(|kernel| !module_matches(kernel, &info))
        .collect();

    if pending.is_empty() {
        println!(
            "{}",
            "  NVIDIA modules are in sync for all installed kernels".dimmed()
        );
        return Ok(());
    }

    println!();
    println!("{}", "=== NVIDIA Module Build (post-update) ===".blue().bold());

    let mut results: Vec<(String, bool, String)> = Vec::new();
    for kernel in &pending {
        let (ok, detail) = sync_kernel(&info, config, kernel);
        results.push((kernel.clone(), ok, detail));
    }

    println!();
    let mut ready: Vec<String> = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    for (kernel, ok, detail) in &results {
        if *ok {
            println!("{} kernel {}: {}", "✓".green(), kernel, detail);
            ready.push(kernel.clone());
        } else {
            println!("{} kernel {}: {}", "✗".red().bold(), kernel, detail);
            failed.push(kernel.clone());
        }
    }
    println!();

    let driver_version = if info.version.is_empty() {
        "unknown".to_string()
    } else {
        info.version.clone()
    };

    if failed.is_empty() {
        println!(
            "{}",
            "✓ NVIDIA kernel modules are ready - it is safe to reboot".green()
        );
        if config.nvidia.notify {
            send_notification(
                "NVIDIA module build complete",
                &format!(
                    "Driver {} built for kernel(s): {}. It is safe to reboot.",
                    driver_version,
                    ready.join(", ")
                ),
                false,
            );
        }
    } else {
        println!(
            "{}",
            "⚠ NVIDIA module build failed - do NOT reboot until this is fixed".yellow().bold()
        );
        println!("  {}", format!("See {} for details.", AKMODS_LOG).dimmed());
        if config.nvidia.notify {
            send_notification(
                "NVIDIA module build FAILED",
                &format!(
                    "Driver {} failed for kernel(s): {}. Do NOT reboot until this is fixed.",
                    driver_version,
                    failed.join(", ")
                ),
                true,
            );
        }
    }

    Ok(())
}

fn sync_kernel(info: &DriverInfo, config: &Config, kernel: &str) -> (bool, String) {
    // Prebuilt modules cannot be built locally.
    if info.kind == DriverKind::Kmod {
        return (
            false,
            "wait for RPM Fusion to publish the matching prebuilt module, then run 'sudo dnf upgrade'"
                .to_string(),
        );
    }

    // Drivers installed with the .run installer are rebuilt by re-running it,
    // unless DKMS took over the module lifecycle.
    if info.kind == DriverKind::Proprietary && !dkms_manages_nvidia() {
        return match resolve_installer(config) {
            Some(path) => {
                println!(
                    "  Rebuilding NVIDIA modules for {} using {}...",
                    kernel,
                    path.display()
                );
                let path = path.to_string_lossy().to_string();
                let _ = run_sudo("sh", &[path.as_str(), "--silent", "--kernel-module-only"]);
                if verify_kernel_module(kernel, &info.version) {
                    (true, "rebuilt with the .run installer".to_string())
                } else {
                    (
                        false,
                        "the .run installer did not produce a working module".to_string(),
                    )
                }
            }
            None => (
                false,
                "no installer_path configured; reinstall the .run driver for this kernel".to_string(),
            ),
        };
    }

    if !kernel_headers_present(kernel) {
        println!("  Installing kernel-devel for {}...", kernel);
        let package = format!("kernel-devel-{}", kernel);
        let _ = run_sudo("dnf", &["install", "-y", package.as_str()]);
    }

    match info.kind {
        DriverKind::Akmod => {
            println!("  Building NVIDIA module for {} with akmods...", kernel);
            let _ = run_sudo("akmods", &["--kernels", kernel]);
            if verify_kernel_module(kernel, &info.version) {
                return (true, "built with akmods".to_string());
            }
            println!("  Retrying with 'akmods --force'...");
            let _ = run_sudo("akmods", &["--force", "--kernels", kernel]);
            if verify_kernel_module(kernel, &info.version) {
                (true, "built with akmods (forced rebuild)".to_string())
            } else {
                (false, format!("akmods build failed, see {}", AKMODS_LOG))
            }
        }
        DriverKind::Dkms | DriverKind::Proprietary => {
            println!("  Building NVIDIA module for {} with dkms...", kernel);
            let _ = run_sudo("dkms", &["autoinstall", "-k", kernel]);
            if verify_kernel_module(kernel, &info.version) {
                (true, "built with dkms".to_string())
            } else {
                (
                    false,
                    "dkms did not produce a working module; check 'dkms status'".to_string(),
                )
            }
        }
        DriverKind::Kmod => unreachable!("kmod handled above"),
    }
}

fn verify_kernel_module(kernel: &str, expected: &str) -> bool {
    match module_version_for_kernel(kernel) {
        Some(version) => {
            expected.is_empty() || compare_versions(&version, expected) == Ordering::Equal
        }
        None => false,
    }
}

fn run_sudo(program: &str, args: &[&str]) -> bool {
    Command::new("sudo")
        .arg(program)
        .args(args)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn is_dnf(config: &Config) -> bool {
    matches!(
        crate::config::resolve_package_manager(config),
        Ok(PackageManagerType::Dnf)
    )
}

fn installer_display(config: &Config) -> Option<String> {
    config.nvidia.installer_path.clone()
}

fn resolve_installer(config: &Config) -> Option<PathBuf> {
    let raw = config.nvidia.installer_path.as_ref()?;
    let expanded = expand_tilde(raw);
    if expanded.chars().any(|c| matches!(c, '*' | '?' | '[')) {
        glob::glob(&expanded).ok()?.flatten().next()
    } else {
        let path = PathBuf::from(expanded);
        path.exists().then_some(path)
    }
}

fn expand_tilde(path: &str) -> String {
    if let Some(rest) = path.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest).to_string_lossy().to_string();
        }
    }
    path.to_string()
}

fn send_notification(title: &str, body: &str, urgent: bool) {
    if which::which("notify-send").is_err() {
        return;
    }
    let _ = Command::new("notify-send")
        .arg("-a")
        .arg("dcli")
        .arg("-u")
        .arg(if urgent { "critical" } else { "normal" })
        .arg(title)
        .arg(body)
        .output();
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compare_versions() {
        assert_eq!(compare_versions("615.78.08", "615.78.08"), Ordering::Equal);
        assert_eq!(
            compare_versions("615.78.08", "615.71.09"),
            Ordering::Greater
        );
        assert_eq!(compare_versions("595.58.03", "615.78.08"), Ordering::Less);
        assert_eq!(compare_versions("580.142", "580.95.05"), Ordering::Greater);
        assert_eq!(compare_versions("3:615.78.08", "615.78.08"), Ordering::Equal);
        assert_eq!(compare_versions("470.256.02", "470.256.01"), Ordering::Greater);
    }

    #[test]
    fn test_parse_numeric_token() {
        let line = "NVRM version: NVIDIA UNIX Open Kernel Module for x86_64  615.71.09  Release Build";
        assert_eq!(parse_numeric_token(line).as_deref(), Some("615.71.09"));
        assert_eq!(parse_numeric_token("no version here"), None);
        assert_eq!(parse_numeric_token(""), None);
    }

    #[test]
    fn test_parse_latest_txt() {
        let text = "615.78.08 615.78.08/NVIDIA-Linux-x86_64-615.78.08.run\n";
        assert_eq!(parse_latest_txt(text).as_deref(), Some("615.78.08"));
        assert_eq!(parse_latest_txt(""), None);
    }

    #[test]
    fn test_parse_kernel_list_sorts_numerically() {
        let output = "6.9.8-200.fc40.x86_64\n6.10.10-100.fc40.x86_64\n6.10.6-200.fc40.x86_64\n";
        let kernels = parse_kernel_list(output);
        assert_eq!(
            kernels,
            vec![
                "6.9.8-200.fc40.x86_64".to_string(),
                "6.10.6-200.fc40.x86_64".to_string(),
                "6.10.10-100.fc40.x86_64".to_string(),
            ]
        );
    }

    #[test]
    fn test_classify_packages() {
        let dkms = vec![
            "kmod-nvidia-open-dkms".to_string(),
            "nvidia-driver".to_string(),
        ];
        assert_eq!(classify_packages(&dkms), Some(DriverKind::Dkms));

        let akmod = vec![
            "akmod-nvidia".to_string(),
            "kmod-nvidia-7.2.11-200.fc44.x86_64".to_string(),
        ];
        assert_eq!(classify_packages(&akmod), Some(DriverKind::Akmod));

        let kmod = vec!["kmod-nvidia-5.14.0-503.el9.x86_64".to_string()];
        assert_eq!(classify_packages(&kmod), Some(DriverKind::Kmod));

        assert_eq!(classify_packages(&[]), None);
    }
}
