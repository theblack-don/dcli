# Shell completions

Generate a script without configuration, elevated privileges or system management:

```sh
# Fish
dcli generate completions fish > ~/.config/fish/completions/dcli.fish

# Bash
eval "$(dcli generate completions bash)"
# or:
# dcli generate completions bash > ~/.local/share/bash-completion/completions/dcli

# Zsh
dcli generate completions zsh > ~/.zfunc/_dcli
```

Only the script is written to stdout. Errors go to stderr. Fish, Bash (4+) and
Zsh (5.2+) are supported. Users generate the scripts on demand, avoiding pre-generated
clutter in the repository.

Scripts are generated from `Cli::command()` using `clap_complete`, compatible with
the existing clap version and Rust 1.74 minimum. Commands, descriptions, flags, nested
subcommands and enum values come from clap. Logical resource names explicitly use
`ValueHint::Other`; the public CLI currently has no filesystem-path argument.
Fish's generator in this version omits positional enum values, so the generator
adds them by reading clap's positional value parsers.

## Local value providers

| Arguments | Suggestions |
| --- | --- |
| `module enable` | Available modules minus enabled modules, when state is known |
| `module disable`, `module run-hook` | Enabled modules when state is known |
| `module upload`, `hooks reset/skip/run` | Available modules |
| `service enable/disable/show` | Local service profiles, filtered by known state for enable/disable |
| `install` | Names in local pacman or APT package databases |
| `remove`, `source remove` | Installed native package names (pacman, dpkg or RPM) |
| `source build/rebuild` | Declared names in YAML source definitions |
| `restore-config` | Local backup names with metadata and an archive |

Providers inherit the CLI's environment. `ConfigPaths` supplies configuration,
legacy directory fallbacks, module paths and host file precedence:
`DCLI_CONFIG_DIR`, then `ARCH_CONFIG_DIR`, then `~/.config/dcli`, then the legacy
`~/.config/arch-config`. This checkout has no `--host` or `--config` option;
the host is selected by the configuration's existing pointer rules.

Module discovery supports legacy YAML/Lua/Nix files and directory modules, at
the same maximum depth of three as `ModuleManager`. Files inside a directory
module are hidden. Services use the existing depth of two. Discovery does not
load manifests or evaluate code. YAML sources are read as data; names come from
the `name` field, including `sources/<directory>/source.yaml`.

YAML host pointers and YAML imports are read without invoking the general
configuration loaders. Imports remain confined to the config root, with size,
depth and file-count limits; invalid or executable imports make state unknown.
Executable top-level or host configurations are never evaluated. If state is
unknown, module/profile providers suggest available names without claiming that
they are enabled or disabled. An explicit YAML pointer `package_manager` remains
authoritative over the host file's setting.

`module list` is deliberately **not** used: it calls `load_config` and
`ModuleManager::list_modules`, which load Lua/Nix configurations and modules.
`resolve_config_path` also evaluates executable pointer configs. Executing those
while pressing Tab could perform expensive detection or arbitrary configured
operations. There is no executable-config snapshot cache; availability remains
useful even when the state cannot be determined safely.

Package queries use only `pacman -Qq/-Slq`, `dpkg-query -W`, `apt-cache pkgnames`
and `rpm -qa`, under a 250 ms `timeout` with stderr suppressed. APT cache-file
creation is disabled explicitly. Results are sorted and deduplicated, output is
bounded to 8 MiB, and missing tools, timeout or failure produce no candidates.
There is no sudo, network access, package database refresh, hook execution, AUR
helper or installation during completion.

The private `dcli __complete -- <words...>` transport identifies the current
argument using the clap tree, including options, the `modules` alias and repeated
`module enable` values. Its first output line is a protocol header; remaining
lines are literal candidates. Bash uses `printf %q` and disables further quoting;
Fish and Zsh use their own literal completion insertion. No candidate is passed
to `eval` or interpolated as shell code. Names with spaces, quotes, `$()`, colons
and other printable characters are supported. Control characters and leading
hyphens are omitted because they cannot be safely represented as these logical
positional values. The transport is private and versioned with the generated
scripts, rather than a public machine-readable CLI API.

## Caching and limits

A representative Arch LXC run measured 2,000-module discovery at 4.4 ms and
installed packages at 13.2 ms (median). Listing 15,312 available pacman packages
took 206 ms cold; cached calls took 16.4 ms (p95 19.5 ms). This is the reason for
adding a cache only to that provider; the benchmark script reports fresh timings.

Only pacman **available** names are cached, on demand, in
`$XDG_CACHE_HOME/dcli/completions/pacman-v1.json` (normally
`~/.cache/dcli/completions/pacman-v1.json`). Module/state discovery and installed
packages have no cache. The cache is JSON data, replaced atomically with a private
temp file, and never modifies configuration or package databases. Unwritable or
invalid cache storage falls back to the live query.

Invalidation fingerprints sizes, inode numbers and nanosecond mtime/ctime for
the sync directory, its `.db` files, pacman's executable, `pacman.conf`, included
configuration files and their parent directories. Adding, replacing or removing
a database/config file invalidates the cache. It is written only if the key still
matches after the live query. Custom `DBPath`/`RootDir`, unsupported include globs
or excessive include/database counts disable caching and leave resolution to
pacman itself. Deleting the cache is always safe. No daemon, periodic polling or
background refresh is added.

Limits:

- Enabled state and package-manager overrides in executable Lua/Nix config are
  unknown; the package manager falls back to the existing distro detection.
- DNF available-package queries are omitted: even cache-only DNF can create cache
  files/logs and has costly startup. RPM installed packages remain supported.
- No remote community module names, AUR, Flatpak catalogs, Nix evaluation or
  system snapshot commands are queried. Local config-backup names are supported.
- Source names inside executable Lua definitions are omitted, rather than guessing
  names from directories. Partial YAML imports still yield availability suggestions.
- Slow/missing package tools can yield no suggestions. `timeout` is optional for
  the CLI but required for live package completion; cached pacman names can still
  be read when valid.

The stable generator was chosen over
[clap_complete's dynamic engine](https://docs.rs/clap_complete/4.5.61/clap_complete/engine/index.html),
which requires `unstable-dynamic` and `clap/unstable-ext`. Minimal shell adapters
keep the existing parser and dependency versions and allow explicit safety bounds.
The enum workaround and Zsh entry-point adaptation are checked against the pinned
version by regeneration and real Tab tests. Reassess this choice when clap's
dynamic interfaces stabilize.

## Optional testing inside Incus (.dcli-work/)

For isolated testing in an Incus container without affecting your host system, development scripts are kept in `.dcli-work/`:

```sh
bash .dcli-work/incus-completions.sh dcli-completions-test
```

The script refuses an existing container name, creates a dedicated Arch Linux
LXC container and installs Rust, build dependencies, Fish, Bash, Zsh and Python
**inside it**. The checkout is transferred as an archive excluding `.git`, the
tracked prebuilt `dcli`, `target` and `.dcli-work`. It uses no bind mount, so tests
cannot change host ownership, Git metadata, dcli installation or personal config.
All host-side temporary artifacts live in the fully ignored `.dcli-work/` folder.
The container is retained for inspection. Use a distinct name for each independent
run; deleting a container is an explicit user action.

The image alias is rolling; to reproduce with a previously saved image, supply
`DCLI_INCUS_IMAGE=<local-fingerprint-or-alias>`. Record the chosen fingerprint and
package versions with the test results; Arch repositories also roll over time.

Useful commands **inside the container** (`/work`):

```sh
cargo build --locked
cargo test --locked
bash ci/completions.sh target/debug/dcli --check
python .dcli-work/test_completions.py
cargo clippy --locked --all-targets
cargo fmt --check
cargo build --release --locked
python .dcli-work/benchmark_completions.py
```

The Python integration suite uses isolated configs, mocked failing package tools
and actual shell sessions over a controlling PTY. It verifies Tab insertion,
options, enums, nested commands, missing/invalid/executable configs, special names,
data updates, provider failures and unchanged config contents/mtime. Rust tests
cover host/import resolution, discovery, context selection and cache invalidation.
The benchmark creates 2,000 modules and measures cold and warm queries against
the container's actual installed packages and repository databases.

To regenerate the versioned assets after modifying clap definitions:

```sh
# Inside the container, with a NATIVE binary:
bash ci/completions.sh target/debug/dcli
```

Copy the resulting `_dcli` and `completions/dcli.*` back to the checkout with
`incus file pull`. CI's native job checks for drift and runs shell tests. Cross
build jobs distribute the verified, architecture-independent scripts without
executing a foreign-architecture binary. PKGBUILD and RPM checks also verify drift.

## Test the fork's Arch package

The stable Arch recipe normally downloads an upstream release. To test **this
checkout**, including uncommitted changes, use the local-source helper:

```sh
incus exec dcli-completions-test -- bash /work/.dcli-work/package-checkout.sh
```

It refuses to run outside LXC, archives the isolated checkout and rewrites only a
container-local copy of `arch/PKGBUILD` to use that archive. It runs `makepkg` as
an unprivileged builder, with release/locked builds, Rust tests and shell tests.
The original `!lto` and bfd linker restrictions are retained. The printed package
directory contains the fork's package and can be inspected with `bsdtar -tf`.

Install it only in that container, using its printed path:

```sh
incus exec dcli-completions-test -- pacman -U --noconfirm /tmp/dcli-package.XXXXXX/dcli-0.2.3-1-x86_64.pkg.tar.zst
incus exec dcli-completions-test -- dcli generate completions fish
```

Do not run the repository's host installer to test this feature. Changing the
host's `/usr/bin/dcli`, its package source or personal configuration is outside
this workflow. No push, release or merge request is performed by these scripts.
