//! Stable clap-generated scripts plus small, read-only local value providers.
//! This module deliberately never calls load_config/load_module: those can execute Lua/Nix.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::hash::{Hash, Hasher};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::Result;
use clap::{CommandFactory, ValueEnum};
use walkdir::WalkDir;

use crate::config::{self, Config, ConfigPaths, PackageManagerType};

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum Shell {
    Bash,
    Fish,
    Zsh,
}

pub fn generate(shell: Shell) -> Result<()> {
    let mut command = crate::Cli::command();
    let generator = match shell {
        Shell::Bash => clap_complete::Shell::Bash,
        Shell::Fish => clap_complete::Shell::Fish,
        Shell::Zsh => clap_complete::Shell::Zsh,
    };
    let mut output = Vec::new();
    clap_complete::generate(generator, &mut command, "dcli", &mut output);
    // Rename only the generated completion entry point, retaining all clap metadata.
    let mut script = String::from_utf8(output)?;
    if matches!(shell, Shell::Fish) {
        // clap_complete 4.5 handles enum options in Fish, but omits positional enums.
        // Fill that gap from the same clap metadata, without a second value list.
        fish_positional_values(&command, &mut Vec::new(), &mut script);
    }
    let script = match shell {
        Shell::Bash => script.replace("_dcli", "_dcli_static"),
        Shell::Zsh => {
            let (definitions, _) = script
                .split_once("\nif [ \"$funcstack[1]\"")
                .ok_or_else(|| anyhow::anyhow!("unsupported clap_complete Zsh entry point"))?;
            definitions.replace("_dcli()", "_dcli_static()")
        }
        Shell::Fish => script,
    };
    let mut stdout = io::stdout().lock();
    stdout.write_all(script.as_bytes())?;
    stdout.write_all(match shell {
        Shell::Bash => BASH.as_bytes(),
        Shell::Fish => FISH.as_bytes(),
        Shell::Zsh => ZSH.as_bytes(),
    })?;
    Ok(())
}

fn fish_positional_values(command: &clap::Command, path: &mut Vec<String>, script: &mut String) {
    if let Some(first) = path.first() {
        for arg in command.get_positionals() {
            if let Some(values) = arg.get_value_parser().possible_values() {
                let names = values
                    .filter(|v| !v.is_hide_set())
                    .map(|v| v.get_name().to_owned())
                    .collect::<Vec<_>>()
                    .join(" ");
                let mut condition = format!("__fish_dcli_using_subcommand {first}");
                for name in path.iter().skip(1) {
                    condition.push_str(&format!("; and __fish_seen_subcommand_from {name}"));
                }
                script.push_str(&format!(
                    "\ncomplete -c dcli -n '{condition}' -f -a '{names}'\n"
                ));
            }
        }
    }
    for subcommand in command.get_subcommands() {
        if subcommand.is_hide_set() {
            continue;
        }
        path.push(subcommand.get_name().to_owned());
        fish_positional_values(subcommand, path, script);
        path.pop();
    }
}

// Line protocol: a fixed header means a dynamic argument was recognized, even
// when no candidates exist. Remaining lines are literal data, never shell code.
const HEADER: &str = "__dcli_values_v1__";
const BASH: &str = r#"
_dcli_local() {
    local -a values=()
    local value quoted
    mapfile -t values < <(command dcli __complete -- "${COMP_WORDS[@]:1:COMP_CWORD}" 2>/dev/null)
    if [[ ${values[0]-} == __dcli_values_v1__ ]]; then
        COMPREPLY=()
        for value in "${values[@]:1}"; do
            printf -v quoted '%q' "$value"
            COMPREPLY+=("$quoted")
        done
        compopt -o noquote +o filenames 2>/dev/null || :
    else
        _dcli_static "$@"
    fi
}
complete -F _dcli_local dcli
"#;
const FISH: &str = r#"
function __dcli_local_values
    set -l words (commandline -opc)
    set -l current (commandline -ct)
    if not command -sq dcli; return; end
    set -l values (command dcli __complete -- $words[2..-1] "$current" 2>/dev/null)
    if test "$values[1]" = __dcli_values_v1__; and test (count $values) -gt 1
        printf '%s\n' $values[2..-1]
    end
end
complete -c dcli -f -a '(__dcli_local_values)'
"#;
const ZSH: &str = r#"
_dcli() {
    local -a values
    values=("${(@f)$(command dcli __complete -- "${words[@]:1:$((CURRENT-1))}" 2>/dev/null)}")
    if [[ ${values[1]-} == __dcli_values_v1__ ]]; then
        values[1]=()
        (( ${#values} )) && compadd -- "${values[@]}"
        return 0
    fi
    _dcli_static "$@"
}
if [ "$funcstack[1]" = "_dcli" ]; then
    _dcli "$@"
else
    compdef _dcli dcli
fi
"#;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Provider {
    Modules,
    DisabledModules,
    EnabledModules,
    Services,
    DisabledServices,
    EnabledServices,
    Installed,
    Available,
    Backups,
    Sources,
}

// Identify the current positional using the actual clap tree. Flags, aliases,
// nested help commands and already filled single positionals must not query data.
fn context(words: &[String]) -> Option<(Provider, &str)> {
    let (prefix, previous) = words.split_last()?;
    let mut root = crate::Cli::command();
    root.build();
    let mut command = &root;
    let mut path = Vec::new();
    let mut position = 0usize;
    let mut after_separator = false;
    let mut pending_value = false;
    for word in previous {
        if pending_value {
            pending_value = false;
            continue;
        }
        if word == "--" && !after_separator {
            after_separator = true;
            continue;
        }
        if !after_separator && word.starts_with('-') {
            let flag = word.split('=').next()?;
            let arg = command.get_arguments().find(|a| {
                a.get_long().is_some_and(|l| flag == format!("--{l}"))
                    || a.get_short().is_some_and(|s| flag == format!("-{s}"))
            })?;
            pending_value = arg.get_action().takes_values() && !word.contains('=');
            continue;
        }
        if !after_separator && position == 0 {
            if let Some(sub) = command.find_subcommand(word) {
                path.push(sub.get_name());
                command = sub;
                continue;
            }
        }
        position += 1;
    }
    if pending_value || (!after_separator && prefix.starts_with('-')) {
        return None;
    }
    let positional = command.get_positionals().next()?;
    if position >= positional.get_num_args()?.max_values() {
        return None;
    }
    let provider = match path.as_slice() {
        ["module", "enable"] => Provider::DisabledModules,
        ["module", "disable" | "run-hook"] => Provider::EnabledModules,
        ["module", "upload"] | ["hooks", "reset" | "skip" | "run"] => Provider::Modules,
        ["service", "enable"] => Provider::DisabledServices,
        ["service", "disable"] => Provider::EnabledServices,
        ["service", "show"] => Provider::Services,
        ["install"] => Provider::Available,
        ["remove"] | ["source", "remove"] => Provider::Installed,
        ["restore-config"] => Provider::Backups,
        ["source", "build" | "rebuild"] => Provider::Sources,
        _ => return None,
    };
    Some((provider, prefix))
}

pub fn complete(words: &[String]) {
    let Some((provider, prefix)) = context(words) else {
        return;
    };
    let mut stdout = io::stdout().lock();
    if writeln!(stdout, "{HEADER}").is_err() {
        return;
    }
    let paths = ConfigPaths::new().ok();
    let values = candidates(provider, paths.as_ref());
    for value in values {
        // Newlines/tabs/control bytes cannot be represented by the line protocol.
        // Leading '-' is also unsafe as a positional value without '--'.
        if !value.starts_with('-')
            && !value.chars().any(char::is_control)
            && value.starts_with(prefix)
            && writeln!(stdout, "{value}").is_err()
        {
            break;
        }
    }
}

fn candidates(provider: Provider, paths: Option<&ConfigPaths>) -> BTreeSet<String> {
    let snapshot = paths.and_then(snapshot);
    if matches!(provider, Provider::Available | Provider::Installed) {
        let pm = snapshot
            .as_ref()
            .and_then(|s| s.config.package_manager.clone())
            .or_else(|| config::detect_package_manager_type().ok());
        return package_names(pm, provider == Provider::Installed);
    }
    let Some(paths) = paths else {
        return BTreeSet::new();
    };
    match provider {
        Provider::Modules | Provider::DisabledModules | Provider::EnabledModules => {
            let names = module_names(&paths.modules_dir());
            select_state(
                names,
                snapshot.as_ref(),
                "modules",
                provider == Provider::EnabledModules,
                provider == Provider::Modules,
            )
        }
        Provider::Services | Provider::DisabledServices | Provider::EnabledServices => {
            let names = file_names(&paths.services_dir(), 2, &["lua"]);
            select_state(
                names,
                snapshot.as_ref(),
                "services",
                provider == Provider::EnabledServices,
                provider == Provider::Services,
            )
        }
        Provider::Backups => std::fs::read_dir(&paths.config_backups_dir)
            .into_iter()
            .flatten()
            .take(20_000)
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .filter_map(|e| e.file_name().into_string().ok())
            .filter_map(|name| name.strip_suffix(".metadata.json").map(str::to_owned))
            .filter(|name| {
                paths
                    .config_backups_dir
                    .join(format!("{name}.tar.gz"))
                    .is_file()
            })
            .collect(),
        Provider::Sources => source_names(&paths.sources_dir()),
        _ => BTreeSet::new(),
    }
}

fn select_state(
    mut names: BTreeSet<String>,
    snapshot: Option<&Snapshot>,
    field: &str,
    enabled: bool,
    all: bool,
) -> BTreeSet<String> {
    if !all {
        if let Some(snapshot) = snapshot.filter(|s| s.complete) {
            let selected = if field == "modules" {
                &snapshot.config.enabled_modules
            } else {
                &snapshot.config.enabled_service_profiles
            };
            if enabled {
                // Keep enabled names even if their files were removed, allowing disable.
                names = selected.iter().cloned().collect();
            } else {
                names.retain(|name| !selected.contains(name));
            }
        }
    }
    names
}

fn file_names(root: &Path, depth: usize, extensions: &[&str]) -> BTreeSet<String> {
    WalkDir::new(root)
        .max_depth(depth)
        .follow_links(false)
        .into_iter()
        .take(20_000)
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter(|e| {
            e.path()
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| extensions.contains(&e))
        })
        .filter_map(|e| {
            e.path()
                .strip_prefix(root)
                .ok()
                .map(|p| p.with_extension("").to_string_lossy().into_owned())
        })
        .collect()
}

fn module_names(root: &Path) -> BTreeSet<String> {
    let entries: Vec<_> = WalkDir::new(root)
        .max_depth(3)
        .follow_links(false)
        .into_iter()
        .take(20_000)
        .filter_map(|e| e.ok())
        .collect();
    let directories: Vec<_> = entries
        .iter()
        .filter(|e| e.file_type().is_dir() && e.path() != root)
        .filter(|e| {
            ["module.lua", "module.yaml", "module.nix"]
                .iter()
                .any(|m| e.path().join(m).is_file())
        })
        .map(|e| e.path())
        .collect();
    let mut names = BTreeSet::new();
    for entry in &entries {
        let path = entry.path();
        let Ok(relative) = path.strip_prefix(root) else {
            continue;
        };
        if directories.contains(&path) {
            names.insert(relative.to_string_lossy().into_owned());
        } else if entry.file_type().is_file()
            && !directories.iter().any(|dir| path.starts_with(dir))
            && path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| ["lua", "yaml", "nix"].contains(&e))
            && !["module.lua", "module.yaml", "module.nix"]
                .iter()
                .any(|m| path.file_name().is_some_and(|n| n == *m))
        {
            names.insert(relative.with_extension("").to_string_lossy().into_owned());
        }
    }
    names
}

fn source_names(root: &Path) -> BTreeSet<String> {
    WalkDir::new(root)
        .max_depth(3)
        .follow_links(false)
        .into_iter()
        .take(20_000)
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter(|e| e.path().extension().is_some_and(|ext| ext == "yaml"))
        .filter(|e| e.path().parent() == Some(root) || e.file_name() == "source.yaml")
        .filter_map(|e| read_small(e.path()))
        .filter_map(|text| serde_yaml::from_str::<serde_yaml::Value>(&text).ok())
        .filter_map(|value| {
            value
                .get("name")
                .and_then(|n| n.as_str())
                .map(str::to_owned)
        })
        .collect()
}

struct Snapshot {
    config: Config,
    complete: bool,
}

// ConfigPaths is shared, but resolve_config_path cannot be reused: even pointer
// detection evaluates Lua/Nix. Read only YAML and honor its host pointer rules.
fn snapshot(paths: &ConfigPaths) -> Option<Snapshot> {
    if paths.config_dir.join("config.lua").exists() || paths.config_dir.join("config.nix").exists()
    {
        return None;
    }
    let text = read_small(&paths.config_file)?;
    let mut config: Config = serde_yaml::from_str(&text).ok()?;
    let complete;
    if config::is_pointer_config_raw(&text) {
        let pm = config.package_manager;
        let file = paths.host_packages_file(&config.host);
        let mut visited = HashSet::new();
        (config, complete) = read_yaml_tree(paths, &file, &mut visited, 0)?;
        if pm.is_some() {
            config.package_manager = pm;
        }
    } else {
        let mut visited = HashSet::new();
        (config, complete) = read_yaml_tree(paths, &paths.config_file, &mut visited, 0)?;
    }
    Some(Snapshot { config, complete })
}

fn read_small(path: &Path) -> Option<String> {
    if !std::fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let mut data = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(1_048_577)
        .read_to_string(&mut data)
        .ok()?;
    (data.len() <= 1_048_576).then_some(data)
}

fn read_yaml_tree(
    paths: &ConfigPaths,
    path: &Path,
    visited: &mut HashSet<PathBuf>,
    depth: usize,
) -> Option<(Config, bool)> {
    if depth > 16 || visited.len() >= 128 {
        return None;
    }
    let path = path.canonicalize().ok()?;
    if !path.starts_with(paths.config_dir.canonicalize().ok()?) {
        return None;
    }
    if !matches!(
        path.extension().and_then(|e| e.to_str()),
        Some("yaml" | "yml")
    ) {
        return None;
    }
    if !visited.insert(path.clone()) {
        return None;
    }
    let mut config: Config = serde_yaml::from_str(&read_small(&path)?).ok()?;
    let mut complete = true;
    for import in config.import.clone() {
        let file = paths.config_dir.join(import);
        match read_yaml_tree(paths, &file, visited, depth + 1) {
            Some((other, known)) => {
                config.merge(other);
                complete &= known;
            }
            None => complete = false,
        }
    }
    Some((config, complete))
}

fn package_names(pm: Option<PackageManagerType>, installed: bool) -> BTreeSet<String> {
    let cache = if pm == Some(PackageManagerType::Pacman) && !installed {
        pacman_cache_key().and_then(|key| {
            dirs::cache_dir().map(|dir| (dir.join("dcli/completions/pacman-v1.json"), key))
        })
    } else {
        None
    };
    if let Some((path, key)) = &cache {
        if let Some(names) = read_package_cache(path, *key) {
            return names;
        }
    }
    let (program, args): (&str, &[&str]) = match (pm, installed) {
        (Some(PackageManagerType::Pacman), true) => ("pacman", &["-Qq"]),
        (Some(PackageManagerType::Pacman), false) => ("pacman", &["-Slq"]),
        (Some(PackageManagerType::Apt), true) => (
            "dpkg-query",
            &["-W", "-f=${db:Status-Status} ${binary:Package}\n"],
        ),
        (Some(PackageManagerType::Apt), false) => (
            "apt-cache",
            &[
                "-o",
                "Dir::Cache::pkgcache=",
                "-o",
                "Dir::Cache::srcpkgcache=",
                "pkgnames",
            ],
        ),
        (Some(PackageManagerType::Dnf), true) => ("rpm", &["-qa", "--qf", "%{NAME}\n"]),
        // DNF cache-only repoquery can still write caches/logs and is too slow;
        // do not invoke it from a completion handler.
        _ => return BTreeSet::new(),
    };
    // coreutils timeout is optional: no tool or a failed query means no values.
    // No shell, user interpolation, AUR helpers, sudo, DB refresh or hooks.
    let Ok(mut child) = Command::new("timeout")
        .args(["--signal=KILL", "0.25s", program])
        .args(args)
        .env("LC_ALL", "C")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return BTreeSet::new();
    };
    let Some(stdout) = child.stdout.take() else {
        return BTreeSet::new();
    };
    // Drain concurrently so a full pipe cannot stall the query; bound memory too.
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout.take(8_388_609).read_to_end(&mut bytes).ok()?;
        (bytes.len() <= 8_388_608).then_some(bytes)
    });
    let status = child.wait();
    let output = reader.join().ok().flatten();
    let Some(output) = output.filter(|_| status.is_ok_and(|s| s.success())) else {
        return BTreeSet::new();
    };
    let names: BTreeSet<String> = String::from_utf8_lossy(&output)
        .lines()
        .filter_map(|line| {
            if program == "dpkg-query" {
                line.strip_prefix("installed ").map(str::to_owned)
            } else {
                Some(line.to_owned())
            }
        })
        .collect();
    if let Some((path, key)) = cache {
        // Never cache a query across a concurrently changed database.
        if pacman_cache_key() == Some(key) {
            write_package_cache(&path, key, &names);
        }
    }
    names
}

#[derive(Serialize, Deserialize)]
struct PackageCache {
    key: u64,
    names: BTreeSet<String>,
}

fn read_package_cache(path: &Path, key: u64) -> Option<BTreeSet<String>> {
    // Ignore symlinks, corruption, missing files and outdated metadata.
    if !std::fs::symlink_metadata(path).ok()?.file_type().is_file() {
        return None;
    }
    let cached: PackageCache = serde_json::from_str(&read_small(path)?).ok()?;
    (cached.key == key).then_some(cached.names)
}

fn write_package_cache(path: &Path, key: u64, names: &BTreeSet<String>) {
    let Some(parent) = path.parent() else { return };
    if std::fs::create_dir_all(parent).is_err() {
        return;
    }
    let Ok(data) = serde_json::to_vec(&PackageCache {
        key,
        names: names.clone(),
    }) else {
        return;
    };
    if data.len() > 1_048_576 {
        return;
    }
    // Atomic replacement, 0600 temp file; no partially-written cache is consumed.
    let Ok(mut file) = tempfile::NamedTempFile::new_in(parent) else {
        return;
    };
    if file.write_all(&data).is_ok() {
        let _ = file.persist(path);
    }
}

fn fingerprint(paths: &BTreeSet<PathBuf>) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    for path in paths {
        let metadata = std::fs::metadata(path).ok()?;
        path.hash(&mut hash);
        metadata.len().hash(&mut hash);
        metadata.mtime().hash(&mut hash);
        metadata.mtime_nsec().hash(&mut hash);
        metadata.ctime().hash(&mut hash);
        metadata.ctime_nsec().hash(&mut hash);
        metadata.ino().hash(&mut hash);
    }
    Some(hash.finish())
}

fn pacman_cache_key() -> Option<u64> {
    let sync = Path::new("/var/lib/pacman/sync");
    let mut files = BTreeSet::from([sync.to_path_buf(), which::which("pacman").ok()?]);
    let mut visited = HashSet::new();
    collect_pacman_config(Path::new("/etc/pacman.conf"), &mut files, &mut visited, 0)?;
    for (index, entry) in std::fs::read_dir(sync).ok()?.enumerate() {
        if index >= 256 {
            return None;
        }
        let path = entry.ok()?.path();
        if path.extension().is_some_and(|e| e == "db") {
            files.insert(path);
        }
    }
    fingerprint(&files)
}

fn collect_pacman_config(
    path: &Path,
    files: &mut BTreeSet<PathBuf>,
    visited: &mut HashSet<PathBuf>,
    depth: usize,
) -> Option<()> {
    if depth > 8 || visited.len() > 128 {
        return None;
    }
    let path = path.canonicalize().ok()?;
    if !visited.insert(path.clone()) {
        return Some(());
    }
    files.insert(path.clone());
    for line in read_small(&path)?.lines() {
        let line = line.split('#').next()?.trim();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key.trim() {
            // Conservatively disable caching for custom DB paths; pacman still
            // performs the live read-only query using its own resolution rules.
            "DBPath" | "RootDir" => return None,
            "Include" => {
                let pattern = value.trim();
                let matches = glob::glob(pattern).ok()?;
                for (index, entry) in matches.enumerate() {
                    if index >= 128 {
                        return None;
                    }
                    collect_pacman_config(&entry.ok()?, files, visited, depth + 1)?;
                }
                // Glob directory changes can introduce/remove included configs.
                let parent = Path::new(pattern).parent()?;
                if parent.to_string_lossy().contains(['*', '?', '[']) {
                    return None;
                }
                files.insert(parent.to_path_buf());
            }
            _ => {}
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(input: &[&str]) -> Vec<String> {
        input.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn follows_clap_context_and_aliases() {
        assert_eq!(
            context(&words(&[
                "--json",
                "modules",
                "enable",
                "--skip-sync",
                "first",
                "s"
            ])),
            Some((Provider::DisabledModules, "s"))
        );
        assert_eq!(
            context(&words(&["module", "disable", ""])),
            Some((Provider::EnabledModules, ""))
        );
        for input in [
            vec!["module", ""],
            vec!["help", "module", "enable", ""],
            vec!["module", "disable", "first", ""],
            vec!["module", "enable", "--s"],
            vec!["module", "download", "--category", ""],
        ] {
            assert_eq!(context(&words(&input)), None, "{input:?}");
        }
        assert_eq!(
            context(&words(&["module", "enable", "--", ""])),
            Some((Provider::DisabledModules, ""))
        );
    }

    fn set(values: Vec<String>) -> BTreeSet<String> {
        values.into_iter().collect()
    }

    fn fixture() -> (tempfile::TempDir, ConfigPaths) {
        let temp = tempfile::tempdir().unwrap();
        // Build paths without process-wide env mutations (tests run in parallel).
        let root = temp.path().to_path_buf();
        let paths = ConfigPaths {
            config_file: root.join("config.yaml"),
            packages_dir: root.join("packages"),
            state_dir: root.join("state"),
            state_file: root.join("state/installed.yaml"),
            hooks_state_file: root.join("state/hooks-executed.yaml"),
            services_state_file: root.join("state/services-state.yaml"),
            defaults_state_file: root.join("state/defaults-state.yaml"),
            theming_state_file: root.join("state/theming-state.yaml"),
            config_backups_dir: root.join("state/config-backups"),
            config_dir: root,
        };
        (temp, paths)
    }

    #[test]
    fn discovers_modules_without_loading_and_hides_directory_internals() {
        let (_temp, paths) = fixture();
        let root = paths.config_dir.join("modules");
        std::fs::create_dir_all(root.join("group/dir")).unwrap();
        for name in [
            "a.yaml",
            "space name.lua",
            "group/dir/module.nix",
            "group/dir/internal.yaml",
            "group/file.nix",
        ] {
            std::fs::write(root.join(name), "INVALID AND NEVER EVALUATED").unwrap();
        }
        assert_eq!(
            module_names(&root),
            set(words(&["a", "space name", "group/dir", "group/file"]))
        );
    }

    #[test]
    fn yaml_host_imports_states_and_invalidation() {
        let (_temp, paths) = fixture();
        std::fs::create_dir_all(paths.config_dir.join("hosts")).unwrap();
        std::fs::write(&paths.config_file, "host: test\npackage_manager: apt\n").unwrap();
        std::fs::write(
            paths.config_dir.join("hosts/test.yaml"),
            "host: test\nimport: [common.yaml]\nenabled_modules: [active]\n",
        )
        .unwrap();
        std::fs::write(
            paths.config_dir.join("common.yaml"),
            "host: common\nenabled_modules: [shared]\n",
        )
        .unwrap();
        let s = snapshot(&paths).unwrap();
        assert!(s.complete);
        assert_eq!(s.config.enabled_modules, words(&["active", "shared"]));
        assert_eq!(s.config.package_manager, Some(PackageManagerType::Apt));
        let names = set(words(&["active", "other"]));
        assert_eq!(
            select_state(names.clone(), Some(&s), "modules", false, false),
            set(words(&["other"]))
        );
        assert_eq!(
            select_state(names.clone(), Some(&s), "modules", true, false),
            set(words(&["active", "shared"]))
        );
        std::fs::write(
            paths.config_dir.join("common.yaml"),
            "host: common\nenabled_modules: [changed]\n",
        )
        .unwrap();
        assert!(snapshot(&paths)
            .unwrap()
            .config
            .enabled_modules
            .contains(&"changed".into()));
        std::fs::write(paths.config_dir.join("common.yaml"), "invalid: [").unwrap();
        let partial = snapshot(&paths).unwrap();
        assert!(!partial.complete);
        assert_eq!(
            select_state(names.clone(), Some(&partial), "modules", true, false),
            names
        );
        std::fs::write(
            paths.config_dir.join("config.lua"),
            "error('must never execute')",
        )
        .unwrap();
        assert!(snapshot(&paths).is_none());
    }

    #[test]
    fn package_cache_invalidates_and_tolerates_corruption() {
        let temp = tempfile::tempdir().unwrap();
        let db = temp.path().join("repo.db");
        let cache = temp.path().join("cache/pacman.json");
        std::fs::write(&db, "first").unwrap();
        let files = BTreeSet::from([db.clone(), temp.path().to_path_buf()]);
        // Create the cache dir before measuring the directory fingerprint.
        std::fs::create_dir_all(cache.parent().unwrap()).unwrap();
        let key = fingerprint(&files).unwrap();
        let names = set(words(&["space name", "quote'file", "dollar$(touch PWNED)"]));
        write_package_cache(&cache, key, &names);
        assert_eq!(read_package_cache(&cache, key), Some(names));
        std::fs::write(&db, "changed contents").unwrap();
        let changed = fingerprint(&files).unwrap();
        assert_ne!(key, changed);
        assert!(read_package_cache(&cache, changed).is_none());
        std::fs::write(&cache, "invalid JSON").unwrap();
        assert!(read_package_cache(&cache, changed).is_none());
        std::fs::remove_file(&db).unwrap();
        assert!(fingerprint(&files).is_none());
    }

    #[test]
    fn cyclic_and_executable_imports_are_partial() {
        let (_temp, paths) = fixture();
        std::fs::write(
            &paths.config_file,
            "host: test\nimport: [config.yaml, executable.lua]\n",
        )
        .unwrap();
        std::fs::write(
            paths.config_dir.join("executable.lua"),
            "error('must never execute')",
        )
        .unwrap();
        assert!(!snapshot(&paths).unwrap().complete);
        std::fs::write(&paths.config_file, "invalid: [").unwrap();
        assert!(snapshot(&paths).is_none());
    }
}
