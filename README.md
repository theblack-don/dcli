# dcli

**A declarative package management tool for Linux** that brings NixOS-style configuration management to Arch Linux, Debian/Ubuntu, and Fedora-based distributions. Define your system in YAML, Lua, or Nix, organize packages into reusable modules, and keep multiple machines in sync. Your configuration is the source of truth.

> **⚠️ BETA SOFTWARE** — Use at your own risk. Keep backups before major changes. dcli is developed by a small team with help from open-source AI models; contributions and bug reports are welcome.

**💖 Support the project:** [Buy me an orange soda on Ko-fi](https://ko-fi.com/theblackdon)

---

## Contents

- [Overview](#overview)
- [Features](#features)
- [Requirements](#requirements)
- [Installation](#installation)
  - [Arch Linux](#arch-linux)
  - [Fedora](#fedora)
  - [Debian/Ubuntu](#debianubuntu)
  - [NixOS](#nixos)
  - [Manual build](#manual-build)
  - [Developer build with distrobox](#developer-build-with-distrobox)
- [Quick start](#quick-start)
- [Nix integration](#nix-integration)
  - [How dcli uses Nix](#how-dcli-uses-nix)
  - [NixOS without Home Manager](#nixos-without-home-manager)
  - [Install Nix](#install-nix)
  - [Enable the required Nix features](#enable-the-required-nix-features)
  - [Add a nixpkgs channel](#add-a-nixpkgs-channel)
  - [Verify the Nix installation](#verify-the-nix-installation)
  - [Nix-based host configuration](#nix-based-host-configuration)
  - [Standalone nix profile mode](#standalone-nix-profile-mode)
  - [Home Manager mode](#home-manager-mode)
  - [Nix package lists](#nix-package-lists)
  - [Flake inputs](#flake-inputs)
  - [Nix modules](#nix-modules)
  - [Nix troubleshooting](#nix-troubleshooting)
- [Configuration](#configuration)
  - [Paths and formats](#paths-and-formats)
  - [Host file reference](#host-file-reference)
  - [Modules](#modules)
  - [Directory modules](#directory-modules)
  - [Dotfiles](#dotfiles)
  - [Lua configuration](#lua-configuration)
  - [Nix configuration](#nix-configuration)
  - [Hook behaviors](#hook-behaviors)
  - [Services](#services)
  - [Default applications](#default-applications)
  - [Theming](#theming)
  - [NVIDIA driver protection](#nvidia-driver-protection)
  - [COPR repositories](#copr-repositories)
  - [Flatpak](#flatpak)
  - [Sequential module processing](#sequential-module-processing)
  - [Backups](#backups)
- [Command reference](#command-reference)
- [Examples](#examples)
- [Multi-machine setup](#multi-machine-setup)
- [Migration](#migration)
- [Troubleshooting](#troubleshooting)
- [Documentation](#documentation)
- [Contributing](#contributing)
- [License](#license)
- [Credits](#credits)

---

## Overview

dcli manages packages and system configuration from a single declarative configuration. It supports native packages, AUR packages (on Arch), Flatpak, Nix, systemd services, default applications, dotfiles, hooks, and backups.

| Package manager | Distributions |
|---|---|
| **pacman** | Arch Linux, Manjaro, EndeavourOS, CachyOS, and other Arch-based distributions |
| **apt** | Debian, Ubuntu, Linux Mint, Pop!_OS, and other Debian-based distributions |
| **dnf** | Fedora, RHEL, CentOS, and other Fedora-based distributions |

Flatpak and Nix are optional and work alongside the native package manager.

## Features

### Package management

- **Declarative configuration** — define packages in YAML, Lua, or Nix
- **Dynamic Lua configs** — hardware detection and conditional package lists
- **Nix configs and packages** — Nix-based host/module files, `nix profile` packages, and Home Manager integration
- **Module system** — reusable groups such as `gaming`, `development`, or `desktop`
- **Host-specific configuration** — share modules while keeping per-machine packages
- **Flatpak support** — app IDs, local `.flatpak` bundles, `.flatpakref` files, remotes, and locales
- **AUR support** — with `paru` or `yay` on Arch-based systems
- **COPR support** — declare Fedora COPR repositories and enable them before `dnf install`
- **Merge and prune** — capture manually installed packages and remove packages no longer declared
- **Conflict detection** — prevent conflicting modules from being enabled together

### System management

- **Systemd services** — enable/disable system and user services, or use reusable service profiles
- **Default applications** — declare browsers, editors, terminals, and custom MIME handlers
- **Dotfiles** — GNU Stow-style symlinks with conflict detection and flexible targets
- **Theming** — GTK, Qt, cursor, icon, and font settings
- **Hooks** — pre/post-install, post-disable, and update hooks with per-hook behavior
- **Backups** — configuration backups plus Timeshift/Snapper snapshots
- **Update checks** — preview native, Flatpak, and Nix updates before applying them
- **NVIDIA checks** — inspect driver/kernel sync without updating
- **Git integration** — push and pull your configuration between machines
- **Build from source** — declaratively build packages with `makepkg` on Arch
- **Self-update** — update the dcli binary from its repository

### Interactive tools

The following commands use `fzf` for interactive selection:

- `dcli search` — package search with preview
- `dcli module enable` / `dcli module disable`
- `dcli service enable` / `dcli service disable`
- `dcli restore` and `dcli restore-config`
- `dcli module run-hook`
- `dcli edit`
- `dcli tui`

### Developer features

- Single self-contained Rust binary
- `--json` output on supported commands
- Config validation with `dcli validate`
- Migration from the legacy `packages/` layout
- Lua module generation helpers (`dcli generate`)

## Requirements

- Linux with systemd and `sudo`
- One of: `pacman`, `apt`, or `dnf`
- A recent stable Rust toolchain **only when building from source**

Optional tools enable extra features:

| Tool | Used for |
|---|---|
| `fzf` | Interactive TUI commands |
| `paru` or `yay` | AUR packages (Arch only) |
| `flatpak` | Flatpak packages |
| `timeshift` or `snapper` | System snapshots |
| `xdg-utils` | Default application handling |
| `nix` | Nix packages and Nix-based configuration |
| `home-manager` | Home Manager mode |
| `git` | Config repository commands |
| `distrobox` | Developer build via `build.sh` |

## Installation

### Arch Linux

#### Binary repository (recommended)

The fastest option on Arch-based distributions. Add the repository to `/etc/pacman.conf`:

```ini
[dcli]
SigLevel = Never
Server = https://theblackdon.gitlab.io/dcli/$arch
```

Then install:

```bash
sudo pacman -Sy dcli
```

The repository ships a pre-built binary and is updated on new releases.

#### AUR (build from source)

```bash
yay -S dcli-arch-git
# or
paru -S dcli-arch-git
```

The AUR package builds the release binary, installs it to `/usr/bin/dcli`, and checks optional dependencies.

Optional packages:

```bash
sudo pacman -S --needed fzf flatpak timeshift xdg-utils git
# Install paru or yay with your preferred AUR method if you need AUR support.
```

### Fedora

Enable the COPR repository and install:

```bash
sudo dnf copr enable theblackdon/dcli
sudo dnf install dcli
```

The COPR package installs `/usr/bin/dcli` and Zsh completions, and updates with `dnf update`.

Optional packages:

```bash
sudo dnf install fzf flatpak xdg-utils git
```

### Debian/Ubuntu

#### APT repository (recommended)

Add the repository and install:

```bash
echo "deb [trusted=yes] https://theblackdon.gitlab.io/dcli/debian ./" | sudo tee /etc/apt/sources.list.d/dcli.list
sudo apt update
sudo apt install dcli
```

Updates are picked up by normal `apt upgrade`.

The prebuilt package targets Debian 12/13 and Ubuntu 22.04/24.04+.

The repository is currently unsigned, so `trusted=yes` is required. This is
the Debian equivalent of the Arch repository's `SigLevel = Never`.

#### Direct .deb download

Download the latest `.deb` from the
[releases page](https://gitlab.com/theblackdon/dcli/-/releases) and install it:

```bash
sudo apt install ./dcli_*.deb
```

#### Build from source

```bash
sudo apt update
sudo apt install -y git curl build-essential
git clone https://gitlab.com/theblackdon/dcli.git
cd dcli
cargo build --release --locked --all-features
sudo install -Dm755 target/release/dcli /usr/local/bin/dcli
sudo install -Dm644 _dcli /usr/share/zsh/vendor-completions/_dcli
```

If Rust is missing, install it with `rustup` first.

Optional packages:

```bash
sudo apt install fzf flatpak xdg-utils git
```

> **Note:** The AUR package is Arch-only. Debian/Ubuntu users can use the APT
> repository, the `.deb`, or build from source.

### NixOS

dcli ships a flake, so no host Rust toolchain is needed to install or build it on NixOS.

#### Nix profile

Enable flakes in `/etc/nixos/configuration.nix`:

```nix
nix.settings.experimental-features = [ "nix-command" "flakes" ];
```

Rebuild once to apply the setting (`sudo nixos-rebuild switch`). For a non-NixOS Nix installation, use the equivalent in `/etc/nix/nix.conf`:

```ini
experimental-features = nix-command flakes
```

Install dcli and check the version:

```bash
nix profile install gitlab:theblackdon/dcli
dcli --version
```

Update or remove it:

```bash
nix profile upgrade --all
nix profile remove dcli
```

To build from a local checkout instead:

```bash
git clone https://gitlab.com/theblackdon/dcli.git
cd dcli
nix build
./result/bin/dcli --version
nix profile install .
```

`./build-nix.sh` is a nix-shell alternative that builds the release binary and installs it to `~/.local/bin`.

#### NixOS system build

Add the flake as an input and install its package from `environment.systemPackages`:

```nix
{
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    dcli.url = "gitlab:theblackdon/dcli";
    dcli.inputs.nixpkgs.follows = "nixpkgs";
  };

  outputs = { self, nixpkgs, dcli }: {
    nixosConfigurations.myhost = nixpkgs.lib.nixosSystem {
      system = "x86_64-linux";
      modules = [
        ./configuration.nix
        ({ pkgs, ... }: {
          environment.systemPackages = [
            dcli.packages.${pkgs.stdenv.hostPlatform.system}.default
          ];
        })
      ];
    };
  };
}
```

With a traditional `/etc/nixos/configuration.nix`, fetch the flake directly:

```nix
{ config, pkgs, ... }:

let
  dcli = builtins.getFlake "gitlab:theblackdon/dcli";
in
{
  nix.settings.experimental-features = [ "nix-command" "flakes" ];

  environment.systemPackages = [
    dcli.packages.${pkgs.stdenv.hostPlatform.system}.default
  ];
}
```

Installing the dcli binary is separate from enabling NixOS system management.
See [NixOS without Home Manager](#nixos-without-home-manager) for declaratively
managing system packages and services.

### Manual build

Build from source on any supported distribution:

```bash
git clone https://gitlab.com/theblackdon/dcli.git
cd dcli
cargo build --release --locked --all-features
sudo install -Dm755 target/release/dcli /usr/local/bin/dcli
```

The release build includes Lua and Nix configuration support. For Nix support you still need the external `nix` binary.

Build requirements:

- A recent stable Rust toolchain
- Arch: `base-devel`
- Debian/Ubuntu: `build-essential`
- Fedora: `@development-tools` or the equivalent build tools

### Developer build with distrobox

For local development, `build.sh` builds inside a distrobox container (Fedora by default) and installs to `~/.local/bin`, so no host Rust toolchain is required. The script works from Fedora, Debian/Ubuntu, and Arch hosts, and supports Debian/Ubuntu-based container images via `DCLI_BUILD_IMAGE`:

```bash
./build.sh              # build, then prompt to install
./build.sh --yes        # build and install without prompting
./build.sh --system     # install to /usr/local/bin with sudo
```

Override the container with `DCLI_BUILD_IMAGE` and `DCLI_BUILD_CONTAINER`. If you change the image, remove the old container first (`distrobox rm dcli-builder`). Because `~/.local/bin` usually takes precedence over `/usr/bin`, a development build shadows a system or COPR installation.

### Verify the installation

```bash
dcli --version
hash -r   # refresh the shell command cache if needed
```

## Quick start

### 1. Initialize a configuration

Choose the format you want to use:

| Command | What it creates |
|---|---|
| `dcli init` | Standard YAML configuration |
| `dcli init --adv` (or `--lua`) | Lua host configuration |
| `dcli init --nix` | Nix host and module files |
| `dcli init --nix-init` | Installs Nix/Home Manager and sets up the integration (run after an init) |
| `dcli init -b` | Bootstrap from BlackDon's example configuration |

`dcli init` asks for a description of the machine and creates:

```text
~/.config/dcli/
├── config.yaml          # Pointer to the active host
├── hosts/
│   └── <hostname>.yaml  # Full host configuration
├── modules/
│   ├── base.yaml        # Packages included on every host
│   └── example.yaml     # Example module
├── scripts/             # Hook scripts
└── state/               # Generated state, ignored by git
```

The default config directory is `~/.config/dcli`. dcli still reads the legacy `~/.config/arch-config` directory if it exists. Override the location with `DCLI_CONFIG_DIR=/path/to/config`.

> **Nix init order:** `dcli init --nix-init` expects an initialized config and installs Nix if needed. If it installs Nix, log out/in (or source the Nix profile) and run it again. `dcli init --nix` only creates Nix-format files; it does not install Nix.

### 2. Edit the host configuration

Edit `~/.config/dcli/hosts/<hostname>.yaml`:

```yaml
host: desktop
description: My desktop computer

enabled_modules:
  - gaming
  - development

packages:
  - firefox
  - discord
  - flatpak:com.spotify.Client

exclude:
  - steam   # exclude a package pulled in by a module

module_processing: parallel
flatpak_scope: user
```

### 3. Create a module

Create `~/.config/dcli/modules/gaming.yaml`:

```yaml
description: Gaming packages

packages:
  - steam
  - lutris
  - wine
  - gamemode

post_install_hook: scripts/setup-gaming.sh
hook_behavior: ask
```

Create the hook script in `~/.config/dcli/scripts/` if you use one.

### 4. Sync the system

```bash
dcli sync --dry-run    # preview changes
dcli sync              # install missing packages, services, defaults, and dotfiles
dcli sync --prune      # also remove managed packages no longer declared
```

`--prune` removes packages that dcli manages. Native and Flatpak removals use `state/installed.yaml`, so unrelated installed packages are not touched. Nix profile packages are compared against the live profile when standalone profile mode is enabled. Add a package name to `exclude` to protect a Nix package installed outside dcli.

`auto_prune: true` in the host config makes `dcli sync` behave like `dcli sync --prune`.

## Nix integration

### How dcli uses Nix

Nix support has three independent parts:

| Feature | What it does | Main settings |
|---|---|---|
| **Nix as a package source** | Installs packages from nixpkgs or named flakes using `nix profile` | `nix_packages`, `nix_flakes`, `nix_gui_packages`, `nix_wrapped_packages` |
| **Nix-based configuration** | Uses `.nix` files for hosts and modules | `dcli init --nix`, `config.nix`, `hosts/*.nix`, `modules/*.nix` |
| **NixOS system** | Generates a NixOS module for system packages/services and runs `nixos-rebuild` | `nix.nixos_enabled`, `nixos.system_packages`, `nixos.config`, `dcli build` |
| **Home Manager** | Manages the user environment through Home Manager | `home_manager_enabled`, `dcli init --nix-init` |

You can use Nix packages without Home Manager, or use Home Manager for a fully declarative user profile. Nix-based host files can be used with either package mode.

### NixOS without Home Manager

dcli can manage a NixOS system directly: system packages, services and flake
NixOS modules are written to a generated module
(`~/.config/dcli/nixos/dcli-system.nix`) that `/etc/nixos/configuration.nix`
imports with one line, while user applications stay on `nix profile`.

A host config enabling NixOS integration looks like this:

```nix
nix = {
  enabled = true;
  nixos_enabled = true;
  nix_profile_enabled = true;
  home_manager_enabled = false;
};

nixos = {
  system_packages = [ "wireguard-tools" ];
  config = ''
    { pkgs, ... }: { services.printing.enable = true; }
  '';
};
```

#### Setup

1. Enable flakes in `/etc/nixos/configuration.nix`, then rebuild once (`sudo nixos-rebuild switch`) so the setting takes effect:

   ```nix
   nix.settings.experimental-features = [ "nix-command" "flakes" ];
   ```

2. Run `dcli init --nixos`. It requires `/etc/NIXOS`, creates `config.nix` and `hosts/<hostname>.nix` if they are missing, and never overwrites existing files. This mode requires Nix config files; convert an existing YAML or Lua config first.

3. Add the printed line to `/etc/nixos/configuration.nix`:

   ```nix
   imports = [ /home/<user>/.config/dcli/nixos/dcli-system.nix ];
   ```

4. Validate and apply the configuration:

   ```bash
   dcli validate
   dcli sync --dry-run
   dcli sync
   ```

`dcli sync` then reconciles the nix profile, regenerates the module and runs
`nixos-rebuild switch`; `dcli sync --no-system` skips the rebuild.
When `nom` (nix-output-monitor) is on `PATH` and the output is a terminal,
dcli pipes the build through it for a live build tree
(add `"nix-output-monitor"` to `nix_packages`). dcli refreshes sudo
credentials first, so nom's redraw cannot hide the password prompt; if sudo
still needs to prompt, it falls back to plain `nixos-rebuild` output.

#### Build commands

| Command | Runs |
|---|---|
| `dcli build` | `nixos-rebuild switch` |
| `dcli build switch` | `nixos-rebuild switch` |
| `dcli build boot` | `nixos-rebuild boot` |
| `dcli build test` | `nixos-rebuild test` |
| `dcli build build` | `nixos-rebuild build` |
| `dcli build dry` | `nixos-rebuild dry-build` |
| `dcli build rollback` | `nixos-rebuild switch --rollback` |
| `dcli build update` | `nixos-rebuild switch --upgrade` |
| `dcli build status` | Integration status, pins, and drift |

Each build command regenerates the NixOS module first; `dcli build rollback`
switches straight to the previous generation. `dcli build` only exists on
NixOS and requires `nix.nixos_enabled = true`.

#### Imperative system packages

```bash
dcli install --system wireguard-tools   # tracked in ~/.config/dcli/nixos/system-packages.yaml
dcli remove --system wireguard-tools
```

`dcli install --system` adds the package to the managed list, which is applied
on the next `dcli sync`; `dcli remove --system` removes it from that list.

> The generated files must be readable by root during evaluation. Keep
> `~/.config` world-readable (the default), or move the generated files under
> `/etc/nixos/` and adjust the import path.

See [docs/NIXOS.md](docs/NIXOS.md) for the full reference and
[docs/NIXOS-MIGRATION.md](docs/NIXOS-MIGRATION.md) for reusing an existing
`/home` partition on a fresh NixOS install.

> **Nix is optional.** dcli works normally without Nix; when `config.nix` exists but `nix` is not installed, dcli falls back to `config.yaml`.

### Install Nix

#### Recommended: let dcli install it

After running `dcli init`, install Nix with:

```bash
dcli nix install
```

What this does:

- **Arch:** installs the `nix` package with `pacman` and enables/starts `nix-daemon`
- **Fedora:** installs `nix` and `nix-daemon` with `dnf`, installs `libgit2` if needed, and enables/starts `nix-daemon`
- **Debian/Ubuntu:** runs the official multi-user Nix installer
- If `nix.home_manager_enabled` is `true`, it also installs Home Manager

On Debian/Ubuntu you may need to log out and back in before `nix` is on your `PATH`.

On Arch-based systems, add your user to the `nix-users` group after installation, then log out and back in:

```bash
sudo usermod -aG nix-users "$USER"
```

#### Manual installation

**Arch Linux:**

```bash
sudo pacman -S --needed nix
sudo systemctl enable --now nix-daemon
sudo usermod -aG nix-users "$USER"
```

Log out and back in after adding the group membership.

**Fedora:**

```bash
sudo dnf install nix nix-daemon libgit2
sudo systemctl enable --now nix-daemon
```

**Debian/Ubuntu:**

```bash
curl --proto '=https' --tlsv1.2 -sSf -L https://nixos.org/nix/install | sh -s -- --daemon
```

Then load the Nix environment (or log out and back in):

```bash
. /nix/var/nix/profiles/default/etc/profile.d/nix-daemon.sh
# or
. ~/.nix-profile/etc/profile.d/nix.sh
```

#### Make sure `nix` is on your PATH

If `nix --version` fails in a new shell, add the profile to your shell configuration:

```bash
# Bash
export PATH="$HOME/.nix-profile/bin:$PATH"

# Zsh
export PATH="$HOME/.nix-profile/bin:$PATH"

# Fish
fish_add_path --move --prepend $HOME/.nix-profile/bin
```

`dcli init --nix-init` can add this line automatically for Bash, Zsh, and Fish.

### Enable the required Nix features

dcli uses `nix eval`, `nix profile`, `nix search`, and optionally flakes. Enable the experimental features in the Nix configuration file:

```bash
sudo mkdir -p /etc/nix
echo 'experimental-features = nix-command flakes' | sudo tee -a /etc/nix/nix.conf
sudo systemctl restart nix-daemon
```

For a single-user installation, edit `~/.config/nix/nix.conf` instead:

```ini
experimental-features = nix-command flakes
```

Why both features:

- `nix-command` is required by `nix eval`, `nix profile`, and `nix search`
- `flakes` is required for `nixpkgs#package` installs and flake-based Home Manager setups

### Add a nixpkgs channel

Nix-based host and module files are evaluated with `import <nixpkgs>`. Make sure a `nixpkgs` channel exists:

```bash
nix-channel --add https://nixos.org/channels/nixpkgs-unstable nixpkgs
nix-channel --update
```

Use `nixos-25.05` instead of `nixpkgs-unstable` if you prefer a stable channel. Home Manager channel mode also uses this channel; `dcli init --nix-init` can set it up for you.

Commands that load a Nix host config need this channel. If `dcli nix install` installs Nix but then fails to evaluate `config.nix`, add the channel and rerun the command.

### Verify the Nix installation

```bash
nix --version
systemctl is-active nix-daemon
nix profile list
dcli nix status
```

`dcli nix status` reports the Nix version, daemon state, Home Manager state, flake state, and whether the generated Home Manager files exist.

### Nix-based host configuration

Create a Nix configuration with:

```bash
dcli init --nix
```

This creates:

```text
~/.config/dcli/
├── config.nix              # Pointer to the active host
├── hosts/
│   └── <hostname>.nix      # Full host configuration
├── modules/
│   ├── base.nix
│   └── example.nix
└── scripts/
```

`config.nix` only points at the active host:

```nix
{ system, pkgs }:

{
  host = "myhost";
}
```

The full host configuration lives in `hosts/<hostname>.nix` (or, if you prefer a directory, `hosts/<hostname>/host.nix`). A complete example:

```nix
{ system, pkgs }:

{
  host = "myhost";
  description = "Nix-configured desktop";

  enabled_modules = [
    "base"
    "development"
  ];

  # Native packages (pacman/apt/dnf)
  packages = [
    "firefox"
    "git"
  ];

  # Flatpak packages
  flatpak_packages = [
    "com.spotify.Client"
  ];

  # CLI packages installed from nixpkgs
  nix_packages = [
    "ripgrep"
    "fd"
    "bat"
  ];

  # GUI packages using the Nix graphics stack
  nix_gui_packages = [
    "goverlay"
    { name = "some-app"; wrapper = false; }
  ];

  # GUI packages wrapped with the host GPU libraries
  nix_wrapped_packages = [
    "ghostty"
  ];

  services = {
    enabled = [ "bluetooth" "sshd" ];
    disabled = [ "cups" ];
    scope = "system";
  };

  config_backups = {
    enabled = true;
    max_backups = 5;
  };

  # Nix integration settings
  nix = {
    enabled = true;
    home_manager_enabled = false;
    nix_profile_enabled = true;
    flake_enabled = false;
    nixpkgs_channel = "nixpkgs-unstable";
    home_manager_channel = "release-25.05";
  };
}
```

The `nix` block controls how dcli uses Nix. It is separate from the package lists above it.

| Field | Default | Description |
|---|---|---|
| `enabled` | `false` | Marks Nix as enabled for update checks and integration. Set to `true` when using Nix. |
| `home_manager_enabled` | `false` | Runs `home-manager switch` during `dcli sync` and uses Home Manager to install nix packages. |
| `nix_profile_enabled` | `false` | Installs packages with `nix profile` (standalone mode, no Home Manager). Ignored when `home_manager_enabled = true`. |
| `allow_unfree` | `false` | Adds `--impure` and `NIXPKGS_ALLOW_UNFREE=1` to `nix profile add/upgrade` so the profile can install unfree packages. Ignored for system packages and Home Manager mode. |
| `flake_enabled` | `false` | Uses flake mode for Home Manager (`flake.nix` + `flake.lock`) instead of channels. |
| `nixpkgs_channel` | `nixpkgs-unstable` | Channel used when Home Manager is installed in channel mode. |
| `home_manager_channel` | `release-25.05` | Home Manager channel used when installing Home Manager in channel mode. |

`dcli init --nix` generates a short `nix` block with `enabled`, `home_manager_enabled`, and `flake_enabled`. Add `nix_profile_enabled = true` for standalone profile mode.

The equivalent YAML block in `hosts/<hostname>.yaml` is:

```yaml
nix:
  enabled: true
  nix_profile_enabled: true
  home_manager_enabled: false
  flake_enabled: false
  nixpkgs_channel: nixpkgs-unstable
  home_manager_channel: release-25.05
```

If you use a directory host config, the file is `hosts/<hostname>/host.nix` and has the same contents.

Validate and apply:

```bash
dcli validate
dcli sync --dry-run
dcli sync
```

Nix config files are evaluated with the external `nix` binary. Commands that need to read the config will fail if Nix is missing (unless a `config.yaml` fallback exists) or if the required experimental features/channel are not configured.

### Standalone nix profile mode

Use this mode when you want packages from nixpkgs without adopting Home Manager.

This mode also works alongside NixOS system management (`nix.nixos_enabled =
true`); `dcli sync --no-system` skips the final `nixos-rebuild switch`.

Set these values in the host config:

```yaml
nix:
  enabled: true
  nix_profile_enabled: true
  home_manager_enabled: false
```

Then declare packages in the host file or a module. In a YAML host file, use the `nix:` prefix for the packages to install and list GUI apps in the wrapper lists:

```yaml
packages:
  - nix:ripgrep
  - nix:fd
  - nix:bat
  - nix:goverlay
  - nix:ghostty

nix_gui_packages:
  - name: goverlay
    wrapper: false   # use the Nix graphics stack; set true for a host-GPU wrapper

nix_wrapped_packages:
  - name: ghostty
    wrapper: true
```

YAML host files require the object form (`name:` plus optional `wrapper:`) for GUI package lists. In a Nix host file, use `nix_packages`, `nix_gui_packages`, and `nix_wrapped_packages` instead; those lists install the packages directly.

During `dcli sync`, packages are installed with:

```bash
nix profile add nixpkgs#<package>
```

An entry may also be a full flake installable, which is passed through
unchanged instead of being prefixed with `nixpkgs#`, or a named flake input
declared in `nix_flakes` — see
[Nix modules → Flake inputs](docs/NIX-MODULES.md#flake-inputs) and
[Flake, path and store installables](docs/NIX-MODULES.md#flake-path-and-store-installables).

`dcli update` upgrades the profile with `nix profile upgrade --all`. `dcli sync --prune` compares the live profile against the declared lists and removes packages that are no longer declared.

Useful commands:

```bash
dcli sync --dry-run    # preview nix profile changes
dcli sync              # install missing packages and create GUI wrappers
dcli update --check    # preview nix profile and other updates
dcli update            # upgrade the profile
dcli sync --prune      # remove undeclared profile packages
dcli nix search helix  # search nixpkgs
dcli nix status        # show Nix/Home Manager status
```

To protect a manually installed nix package from pruning, add it to `exclude`:

```yaml
exclude:
  - my-manual-nix-package
```

### Home Manager mode

Home Manager gives you a declarative user environment managed through `home-manager switch`.

Initialize the integration after creating a config. If you use Nix config files, run `dcli init --nix` first, then `dcli init --nix-init`. If you use a Nix host config, enable the experimental features and add the nixpkgs channel first (see above):

```bash
dcli init --nix-init
```

The command:

1. Installs Nix if it is missing (then asks you to log out/in and rerun)
2. Offers to migrate an existing `~/.config/home-manager/home.nix`
3. Creates `~/.config/dcli/home-manager/`
4. Asks whether to use flakes (recommended) or channels
5. Installs Home Manager
6. Adds the `nix` block to a YAML host config, or prints the block to paste into a Lua/Nix host config
7. Adds `~/.nix-profile/bin` to Bash, Zsh, or Fish configuration when possible

Typical files:

```text
~/.config/dcli/home-manager/
├── home.nix                 # Shared Home Manager configuration
├── flake.nix                # Flake mode
├── flake.lock               # Flake mode
├── dcli-packages.nix        # Legacy/root package file
└── hosts/
    └── <hostname>/
        ├── dcli-packages.nix  # Generated from dcli's nix packages
        └── packages.nix       # Your per-host Home Manager packages
```

If dcli generated `home.nix` in flake mode, set `home.username` and `home.homeDirectory` before the first switch. The template uses `changeme` placeholders. Adjust `home.stateVersion` if your Home Manager release expects a different version.

Enable Home Manager in the host config:

```yaml
nix:
  enabled: true
  home_manager_enabled: true
  nix_profile_enabled: false
  flake_enabled: true
  nixpkgs_channel: nixpkgs-unstable
  home_manager_channel: release-25.05
```

Set `flake_enabled: false` if you chose channel mode during `dcli init --nix-init`.

For a Nix host file, use the equivalent attrset:

```nix
nix = {
  enabled = true;
  home_manager_enabled = true;
  nix_profile_enabled = false;
  flake_enabled = true;
  nixpkgs_channel = "nixpkgs-unstable";
  home_manager_channel = "release-25.05";
};
```

Apply changes:

```bash
dcli update --check # preview Home Manager flake input updates and other sources
dcli sync           # regenerates dcli-packages.nix and runs home-manager switch
dcli nix switch     # run home-manager switch directly
dcli nix update     # update channels or flake inputs, then switch
dcli nix status     # inspect the current state
```

With `flake_enabled: true`, `dcli nix update` runs `nix flake update` before switching. With channels, it runs `nix-channel --update`.

### Nix package lists

How you declare nix packages depends on the config format:

| Format | CLI nix packages | GUI / wrapped lists |
|---|---|---|
| YAML host | `packages: ["nix:helix"]` | `nix_gui_packages` / `nix_wrapped_packages` control wrappers; also list the app with `nix:` in `packages` |
| YAML module | `nix_packages: [helix]` | not supported |
| Lua host | `packages = { "nix:helix" }` | not supported |
| Lua module | `nix_packages = { "helix" }` | not supported |
| Nix host / module | `nix_packages = [ "helix" ];` | `nix_gui_packages` / `nix_wrapped_packages` install and wrap |

| List | Purpose | Wrapper default |
|---|---|---|
| `nix_packages` | CLI packages installed from nixpkgs | n/a |
| `nix_gui_packages` | GUI apps intended for the Nix-provided graphics stack | Nix files: `false`; YAML: set `wrapper: false` explicitly |
| `nix_wrapped_packages` | GUI apps wrapped to use the host GPU libraries (nixGL-style) | `true` |

In standalone profile mode, dcli also creates launcher scripts in `~/.local/bin/` and desktop entries in `~/.local/share/applications/` for GUI packages. For wrapped packages, host graphics libraries are symlinked into `~/.local/share/dcli/nix-gui-libs/`. When the current host's nix profile does not contain a wrapped package — for example, when the same home directory is shared with a non-nix distro — the launcher falls back to the distro-provided binary on `PATH`.

Wrapped launchers are GPU-vendor aware. Each time the app starts, the wrapper detects the installed GPU from the PCI display controllers: AMD/Intel systems pin the Mesa EGL vendor plus the radeon/intel Vulkan ICD, while single-GPU NVIDIA systems use the proprietary driver. Detection happens at launch rather than at sync time, so a home directory shared between machines with different GPUs keeps working without re-syncing. NVIDIA-only libraries are still linked when present; the vendor override prevents them from being selected on AMD/Intel.

Choose `nix_wrapped_packages` when the Nix graphics stack cannot create a GL context, which is common on NVIDIA systems after a driver update. Use `nix_gui_packages` for apps that work with the Nix stack.

Either GUI list also accepts the object form:

```nix
nix_gui_packages = [
  { name = "some-app"; wrapper = false; }
];
```

YAML equivalent:

```yaml
nix_gui_packages:
  - name: some-app
    wrapper: false
```

Notes:

- `dcli sync --dry-run` previews nix package and wrapper changes.
- Pruning only applies to standalone profile mode. Home Manager owns its own package set.
- `nix:` prefixes also work in a regular `packages` list, e.g. `"nix:helix"`.
- YAML host wrapper lists are applied in standalone profile mode. In Home Manager mode, declare GUI apps with `nix:` in `packages` (or use a Nix host config) so they are included in `dcli-packages.nix`.

### Flake inputs

Nix host and module files can declare named flake inputs with `nix_flakes`,
then install packages from them with `"<input>#<attr>"`:

```nix
{ system, pkgs }:

{
  nix_flakes = {
    helium = {
      url = "github:amaanq/helium-flake";

      # Optional pin: use one of these, not both.
      # ref = "main";
      # rev = "0123456789abcdef0123456789abcdef01234567";

      follows = {
        nixpkgs = "nixpkgs";
      };
    };
  };

  nix_packages = [
    "helium#default"
    # "helium#packages.x86_64-linux.default"
  ];

  nix_gui_packages = [
    {
      name = "helium";        # binary/launcher name
      flake = "helium";
      package = "default";    # optional; defaults to "default"
      wrapper = false;
    }
  ];
}
```

- **Home Manager flake mode:** `dcli sync` writes the inputs into
  `~/.config/dcli/home-manager/flake.nix` and generates
  `inputs.helium.packages.${system}.default` in `dcli-packages.nix`. Enable
  flakes with `nix.flake_enabled = true`.
- **Standalone profile mode:** `helium#default` is installed as
  `github:amaanq/helium-flake#default`. `follows` is passed to `nix profile add`
  as `--override-input nixpkgs nixpkgs`.
- Full flake installables such as `github:owner/repo#pkg` still work in
  standalone mode. In Home Manager mode, declare a named `nix_flakes` input
  instead.
- `nix_flakes` can be declared in a `.nix` host or any enabled `.nix` module.
  Inputs are merged; conflicting definitions for the same name are an error.

`dcli sync` manages a marked block in the Home Manager `flake.nix`. Inputs are
added/updated by name, but removing an input from `nix_flakes` does not delete
it automatically, so other hosts sharing the flake keep working. Remove the
generated line manually if you no longer need it.

See [Nix modules → Flake inputs](docs/NIX-MODULES.md#flake-inputs) for the full
reference.

### Nix modules

Create a Nix module:

```bash
dcli module create my-tools --nix
```

Or create `~/.config/dcli/modules/my-tools.nix` manually:

```nix
{ system, pkgs }:

{
  description = "Development tools";

  packages = [
    "git"
    "neovim"
  ];

  flatpak_packages = [
    "com.spotify.Client"
  ];

  nix_packages = [
    "ripgrep"
    "fd"
  ];

  nix_gui_packages = [
    "goverlay"
  ];

  nix_wrapped_packages = [
    "ghostty"
  ];

  services = {
    enabled = [ "docker" ];
    disabled = [ "cups" ];
    scope = "system";
  };

  conflicts = [ "other-module" ];

  post_install_hook = "scripts/setup.sh";
  hook_behavior = "ask";
}
```

Directory modules can use `module.nix` as the manifest:

```text
modules/my-tools/
├── module.nix
├── packages.nix
├── scripts/
│   └── setup.sh
└── dotfiles/
```

The `system` argument is an attribute set of system facts, not the Nix system string. Examples:

```nix
{ system, pkgs }:

{
  packages =
    if system.hardware.has_nvidia then
      [ "nvidia" "nvidia-utils" ]
    else if system.hardware.has_amd_gpu then
      [ "mesa" "vulkan-radeon" ]
    else
      [];
}
```

Common facts include `system.hostname`, `system.distro`, `system.kernel_version`, `system.hardware.has_nvidia`, `system.hardware.is_laptop`, `system.desktop.is_wayland`, `system.package.installed`, and `system.service.enabled`. The `pkgs` argument gives you the nixpkgs package set.

See [docs/NIX-MODULES.md](docs/NIX-MODULES.md) for the full field reference.

### Nix troubleshooting

**`nix: command not found`**

Load the Nix profile or start a new login shell:

```bash
. ~/.nix-profile/etc/profile.d/nix.sh
# or log out and back in
```

**`experimental Nix feature 'nix-command' is disabled`**

Add the features and restart the daemon:

```bash
sudo sh -c 'echo "experimental-features = nix-command flakes" >> /etc/nix/nix.conf'
sudo systemctl restart nix-daemon
```

**`file 'nixpkgs' was not found in the Nix search path`**

Add and update the channel:

```bash
nix-channel --add https://nixos.org/channels/nixpkgs-unstable nixpkgs
nix-channel --update
```

**`nix-daemon` is not running**

```bash
sudo systemctl enable --now nix-daemon
systemctl status nix-daemon
```

**Permission denied while connecting to `nix-daemon` (Arch)**

Add your user to the `nix-users` group, then log out and back in:

```bash
sudo usermod -aG nix-users "$USER"
```

**Home Manager is not installed**

Set `nix.home_manager_enabled: true` in the host config, then run:

```bash
dcli nix install
```

**`config.nix` is ignored**

dcli only evaluates Nix config files when the `nix` binary is installed and the required features are enabled. Check:

```bash
dcli nix status
dcli validate
```

If Nix is unavailable, dcli falls back to `config.yaml`.

**A GUI app fails to create an OpenGL/EGL context**

Move it from `nix_gui_packages` to `nix_wrapped_packages`, or set `{ name = "app"; wrapper = true; }`.

**Flake update or switch fails**

Check that flakes are enabled, then inspect the Home Manager directory:

```bash
cd ~/.config/dcli/home-manager
nix flake update
dcli nix switch
```

## Configuration

### Paths and formats

dcli looks for its configuration in this order:

1. `DCLI_CONFIG_DIR` environment variable
2. `ARCH_CONFIG_DIR` environment variable (legacy)
3. `~/.config/dcli` (default)
4. `~/.config/arch-config` (legacy fallback)

Use one top-level config format at a time:

- `config.yaml`
- `config.lua`
- `config.nix`

`config.lua` and `config.nix` cannot both exist. The host file is selected by the `host` field in the pointer config and can be:

```text
hosts/<hostname>.yaml
hosts/<hostname>.lua
hosts/<hostname>.nix
hosts/<hostname>/host.lua
hosts/<hostname>/host.nix
```

`config.yaml` only needs to point at the host:

```yaml
host: myhost
package_manager: pacman   # optional; auto-detected
```

The full configuration lives in the host file. Modules can be YAML, Lua, or Nix files, and formats can be mixed across modules.

### Host file reference

A complete YAML host file:

```yaml
host: desktop
description: Gaming and development desktop

# Import shared configuration files (optional)
import:
  - hosts/shared/common.yaml

# Modules enabled on this host
enabled_modules:
  - gaming
  - development

# Host-specific packages
packages:
  - firefox
  - discord
  - flatpak:com.spotify.Client
  - name: org.videolan.VLC
    type: flatpak
    remote: flathub
    languages: ["*"]

# Exclude packages from base or modules
exclude:
  - steam

# Systemd services
services:
  scope: system
  enabled:
    - bluetooth
    - sshd
  disabled:
    - cups

# Default applications
default_apps:
  scope: system
  browser: firefox
  text_editor: code
  file_manager: thunar
  terminal: kitty
  video_player: vlc
  audio_player: spotify
  image_viewer: gwenview
  pdf_viewer: okular
  mime_types:
    application/pdf: okular

# Desktop theming (optional)
theming:
  scope: user
  theme: catppuccin-mocha
  icons: tela-purple-dark
  dark_or_light: dark
  cursor:
    theme: Bibata-Modern-Ice
    size: 24
  font:
    family: JetBrainsMono Nerd Font
    size: 11
  gtk:
    decorations: true
    primary_button: "menu"
    enable_animations: true
  qt:
    backend: auto
    style: kvantum
    icon_theme: tela-purple-dark
  env_vars:
    GTK_THEME: catppuccin-mocha

# Flatpak settings
flatpak_scope: user           # "user" or "system"
flatpak_remote: flathub       # optional default remote
flatpak_languages: ["*"]      # optional; "*" installs all locales

# Fedora/dnf COPR repositories to enable before installing packages
copr_repos:
  - theblackdon/dcli

# Package and module behavior
auto_prune: false             # prune removed packages on every sync
module_processing: parallel   # "parallel" or "sequential"
strict_package_order: false   # only used with sequential processing
aur_helper: paru              # Arch only; auto-detected if omitted
package_manager: pacman       # pacman, apt, or dnf; auto-detected if omitted
editor: nano                  # falls back to $EDITOR

# Sync behavior
sync_sudo: false              # run sync operations with sudo
auto_commit: false            # git commit after a successful sync

# Configuration backups
config_backups:
  enabled: true
  max_backups: 5              # 0 = unlimited

# System snapshots (Timeshift/Snapper)
system_backups:
  enabled: true
  backup_on_sync: true
  backup_on_update: true
  tool: timeshift             # timeshift or snapper
  snapper_config: root
  max_backups: 5

# Nix integration
nix:
  enabled: false
  nix_profile_enabled: false
  home_manager_enabled: false
  flake_enabled: false
  nixpkgs_channel: nixpkgs-unstable
  home_manager_channel: release-25.05

# Reusable service profiles (files in services/)
enabled_service_profiles: []

# Update hooks
update_hooks:
  pre_update: "scripts/pre-update.sh"
  post_update: "scripts/post-update.sh"
  behavior: ask               # ask, always, once, skip
  devel: false                # update VCS packages (-git, -svn, etc.)
  run_as_user: false

# NVIDIA driver protection (Fedora/dnf only)
nvidia:
  enabled: false
  driver: auto                # auto, akmod, kmod, dkms, proprietary
  check_updates: true
  notify: true
  # installer_path: ~/Downloads/NVIDIA-Linux-x86_64-*.run
```

For Nix host files, see [Nix-based host configuration](#nix-based-host-configuration).

### Modules

A module is a reusable package list. YAML module:

```yaml
description: Gaming packages

packages:
  - steam
  - lutris
  - wine
  - flatpak:com.spotify.Client

conflicts:
  - office-suite

pre_install_hook: scripts/pre-setup.sh
post_install_hook: scripts/setup-gaming.sh
hook_behavior: ask
```

Modules can also define:

- `nix_packages` (all module formats); `nix_gui_packages` / `nix_wrapped_packages` (Nix modules only)
- `services` (enabled, disabled, scope)
- `deb_packages` (local `.deb` files)
- `package_files` (directory modules)
- `dotfiles_sync` / `dotfiles` (directory modules)
- `author`, `version`, `category`, `tags`, `license`, `upstream_url` (directory modules / sharing metadata)

Manage modules with:

```bash
dcli module list
dcli module enable gaming
dcli module enable gaming --skip-sync
dcli module disable gaming
dcli module run-hook gaming
dcli module create my-module
dcli module create my-module --lua
dcli module create my-module --nix
```

`dcli module enable` and `dcli module disable` cannot edit Lua or Nix host files automatically. For those formats, update `enabled_modules` manually.

### Directory modules

For larger modules, use a directory:

```text
modules/hyprland/
├── module.yaml
├── packages.yaml
├── wayland-tools.yaml
├── scripts/
│   └── install-hypr-dotfiles.sh
└── dotfiles/
    ├── hypr/
    └── waybar/
```

`module.yaml`:

```yaml
description: Hyprland window manager

package_files:
  - packages.yaml
  - wayland-tools.yaml

post_install_hook: scripts/install-hypr-dotfiles.sh
hook_behavior: ask

dotfiles_sync: true
```

If `package_files` is omitted, dcli automatically loads all `*.yaml` files in the module directory except `module.yaml`. A directory module can use `module.nix`, `module.lua`, or `module.yaml`; precedence is `module.nix` > `module.lua` > `module.yaml`.

See [docs/DIRECTORY-MODULES.md](docs/DIRECTORY-MODULES.md) for details.

### Dotfiles

Directory modules can sync dotfiles in two ways.

**Automatic sync** — every directory under `dotfiles/` is symlinked into `~/.config/`:

```yaml
dotfiles_sync: true
```

```text
modules/hyprland/
├── module.yaml
└── dotfiles/
    ├── hypr/      → ~/.config/hypr
    └── waybar/    → ~/.config/waybar
```

**Explicit sync** — map individual files or directories to custom targets:

```yaml
dotfiles:
  - source: .zshrc
    target: ~/.zshrc
  - source: config/starship.toml
    target: ~/.config/starship.toml
```

Each entry supports optional `mode`, `ignore`, and `on_conflict` fields:

```yaml
dotfiles:
  # Link one file (default)
  - source: .zshrc
    target: ~/.zshrc

  # Create real directories and link only the files inside them
  - source: trees/nvim
    target: ~/.config/nvim
    mode: tree
    ignore:
      - "plugin/**"
      - "*.log"

  # Keep a real copy; dcli refuses to overwrite local edits
  - source: config/starship.toml
    target: ~/.config/starship.toml
    mode: copy

  # Refuse to touch an existing real path instead of backing it up
  - source: config/kitty
    target: ~/.config/kitty
    on_conflict: abort
```

**Hybrid mode** — use both. The same target may not be provided by both
`dotfiles_sync` and an explicit entry; that is a hard error.

```yaml
dotfiles_sync: true
dotfiles:
  - source: kitty
    target: ~/.config/kitty-hypr
  - source: .zshrc
    target: ~/.zshrc
```

dcli tracks ownership in state, detects conflicts when multiple modules target
the same path, backs up existing files before creating symlinks, and can prune
dotfiles from disabled modules:

```bash
dcli dotfiles status          # read-only drift report
dcli dotfiles diff            # expected vs live
dcli dotfiles apply --dry-run # preview the plan
dcli dotfiles apply           # link, heal, or back up as needed
dcli dotfiles doctor          # check state and repair links
dcli sync
dcli sync --dry-run           # includes the dotfile plan
dcli sync --force-dotfiles    # replace foreign links
dcli sync --prune             # remove links owned by disabled modules
```

Backups live under `state/hosts/<host>/dotfiles-backups/`. They are never
deleted by prune; restore one explicitly with `dcli dotfiles restore`.

A dotfiles-only module needs no packages:

```yaml
# modules/dotfiles/module.yaml
description: Personal dotfiles
dotfiles_sync: true
```

See [docs/DOTFILES.md](docs/DOTFILES.md) for ownership rules, conflict
policies, the full command surface, and troubleshooting.

### Lua configuration

Lua host and module files are dynamic and can query hardware and system state.

Create a Lua host config:

```bash
dcli init --adv
```

Example `hosts/<hostname>.lua`:

```lua
local packages = {}

if dcli.hardware.has_nvidia() then
    table.insert(packages, "nvidia")
    table.insert(packages, "nvidia-utils")
elseif dcli.hardware.has_amd_gpu() then
    table.insert(packages, "mesa")
    table.insert(packages, "vulkan-radeon")
end

return {
    host = dcli.system.hostname(),
    description = "Auto-configured system",
    packages = packages,
    enabled_modules = { "base", "desktop" }
}
```

Available APIs:

| Namespace | Examples |
|---|---|
| `dcli.hardware` | `cpu_vendor()`, `gpu_vendors()`, `has_nvidia()`, `is_laptop()` |
| `dcli.system` | `hostname()`, `distro()`, `kernel_version()`, `memory_total_mb()` |
| `dcli.package` | `is_installed()`, `version()`, `is_available()` |
| `dcli.file` | `exists()`, `read()`, `read_lines()` |
| `dcli.env` | `get()`, `home()`, `user()`, `config_dir()` |
| `dcli.util` | `contains()`, `merge()`, `version_compare()` |
| `dcli.log` | `info()`, `warn()`, `error()`, `debug()` |
| `dcli.service` | `is_active()`, `is_enabled()` |
| `dcli.power` | `on_battery()`, `battery_percent()` |
| `dcli.security` | `has_secureboot()`, `has_tpm()` |
| `dcli.desktop` | `environment()`, `is_wayland()` |
| `dcli.boot` | `bootloader()`, `is_uefi()` |
| `dcli.network` | `has_wifi()`, `is_connected()` |
| `dcli.audio` | `has_pipewire()`, `audio_server()` |
| `dcli.storage` | `has_ssd()`, `root_filesystem()` |

Learn more:

- [Lua host configuration](docs/LUA-HOSTS.md)
- [Lua modules](docs/LUA-MODULES.md)
- [Complete Lua API reference](docs/DCLI-LUA-API.md)

Limitations for Lua and Nix configs:

- `dcli module enable/disable` cannot edit `.lua` or `.nix` host/config files; edit `enabled_modules` manually.
- `dcli service enable/disable` cannot write to `.lua` or `.nix` configs; edit `enabled_service_profiles` or the services section manually.
- `dcli edit` does not list `.lua` or `.nix` configs; open those files directly.

### Nix configuration

Nix hosts use the `nix` block described in [Nix-based host configuration](#nix-based-host-configuration). Nix modules can use the same package fields as YAML modules, plus `flatpak_packages`, `nix_packages`, `nix_gui_packages`, and `nix_wrapped_packages`.

See [docs/NIX-MODULES.md](docs/NIX-MODULES.md) for the complete module reference.

### Hook behaviors

Hooks can run before installation, after installation, after a module is disabled, and around system updates.

```yaml
# Module hooks
pre_install_hook: "scripts/pre-setup.sh"
pre_hook_behavior: always

post_install_hook: "scripts/post-setup.sh"
post_hook_behavior: ask

# Legacy single behavior (applies to both unless overridden)
hook_behavior: once

# Run a hook as the current user or a specific user instead of root
run_hooks_as_user: true
# run_hooks_as_user: "myusername"
```

| Behavior | Description |
|---|---|
| `ask` | Prompt before running (default) |
| `always` | Run every sync |
| `once` | Run once, then remember |
| `skip` | Never run |

Update hooks run before and after `dcli update`:

```yaml
update_hooks:
  pre_update: "scripts/pre-update.sh"
  post_update: "scripts/post-update.sh"
  behavior: ask
  devel: false
  run_as_user: false
```

```bash
dcli update              # runs update hooks if configured
dcli update --no-hooks   # skip hooks
dcli update --devel      # update -git packages
dcli hooks list
dcli hooks reset update_pre
dcli hooks skip update_post
```

Hook management:

```bash
dcli hooks list
dcli hooks run gaming
dcli hooks run gaming --pre
dcli hooks reset gaming
dcli hooks skip gaming
dcli hooks reset gaming --disable
```

### Services

Declare systemd services in the host config:

```yaml
services:
  scope: system       # "system" or "user"
  enabled:
    - bluetooth
    - sshd
    - docker
  disabled:
    - cups
```

`dcli sync` enables and starts services in `enabled`, and stops and disables services in `disabled`. Service names may be written with or without the `.service` suffix.

Bootstrap from the current system:

```bash
dcli merge --services --dry-run
dcli merge --services
dcli merge --services --user   # user services
```

Reusable service profiles live in `~/.config/dcli/services/`:

```lua
-- services/gaming.lua
return {
    description = "Gaming services",
    services = {
        enabled = { "sunshine.service" },
        disabled = {},
    },
}
```

```bash
dcli service list
dcli service enable gaming
dcli service disable gaming
dcli service show gaming
```

See [docs/SERVICES.md](docs/SERVICES.md) for more information.

### Default applications

Declare default applications by category or by MIME type:

```yaml
default_apps:
  scope: system
  browser: firefox
  text_editor: code
  file_manager: thunar
  terminal: kitty
  video_player: vlc
  audio_player: spotify
  image_viewer: gwenview
  pdf_viewer: okular
  mime_types:
    application/pdf: okular
    image/svg+xml: inkscape
```

Supported category fields:

| Field | Typical MIME types |
|---|---|
| `browser` | `text/html`, `x-scheme-handler/http(s)` |
| `text_editor` | `text/plain`, `text/x-*` |
| `file_manager` | `inode/directory` |
| `terminal` | `x-scheme-handler/terminal` |
| `video_player` | `video/*` |
| `audio_player` | `audio/*` |
| `image_viewer` | `image/*` |
| `pdf_viewer` | `application/pdf` |

Bootstrap from the current system:

```bash
dcli merge --defaults --dry-run
dcli merge --defaults
```

Requires `xdg-utils` (for `xdg-mime`). Default apps sync automatically during `dcli sync`.

### Theming

Theming can be declared alongside packages:

```yaml
theming:
  scope: user
  theme: catppuccin-mocha
  icons: tela-purple-dark
  dark_or_light: dark
  cursor:
    theme: Bibata-Modern-Ice
    size: 24
  font:
    family: JetBrainsMono Nerd Font
    size: 11
  gtk:
    decorations: true
    primary_button: "menu"
    enable_animations: true
  qt:
    backend: auto       # auto, kde, qt5ct
    style: kvantum
    icon_theme: tela-purple-dark
  env_vars:
    GTK_THEME: catppuccin-mocha
```

Theming is applied during `dcli sync` in the default parallel processing mode.

### NVIDIA driver protection

On Fedora/dnf systems, `dcli update` can guard against NVIDIA driver and kernel mismatches, a common cause of a black screen after a kernel update:

```yaml
nvidia:
  enabled: true
  driver: auto          # auto, akmod, kmod, dkms, proprietary
  check_updates: true   # check for newer driver versions
  notify: true          # desktop notification when a module build finishes
  # installer_path: ~/Downloads/NVIDIA-Linux-x86_64-*.run
```

During `dcli update`, dcli:

1. Checks that the installed driver matches the module built for the running kernel, and checks any newer installed kernel for a matching module. If something is missing, it prints the remediation command and asks before continuing.
2. Reports newer driver versions from dnf or NVIDIA's download site.
3. Builds missing kernel modules after the update and sends a notification when compilation finishes.

```bash
dcli update --nvidia            # check driver/kernel sync only
dcli update --check --nvidia    # check updates and NVIDIA status
dcli update                     # run the update (includes the NVIDIA check)
dcli update --no-nvidia         # skip the check and post-update build
```

`--nvidia` explicitly runs the check even when the `nvidia` section is disabled in the host config. It is only supported on Fedora/dnf systems and cannot be combined with `--json`.

Detection covers RPMFusion `akmod-nvidia`, prebuilt `kmod-nvidia`, DKMS packages, and the proprietary `.run` installer.

### COPR repositories

On Fedora/RHEL systems, declare COPR repositories that must be enabled before dcli installs native packages:

```yaml
# YAML host, module, or package list
copr_repos:
  - theblackdon/dcli
  - owner/project
```

```lua
-- Lua host, module, or package file
copr_repos = { "theblackdon/dcli", "owner/project" },
```

```nix
# Nix host or module
copr_repos = [ "theblackdon/dcli" "owner/project" ];
```

During `dcli sync`, repositories from the host, package lists, and enabled modules are collected, deduplicated, and enabled with:

```bash
sudo dnf -y copr enable owner/project
```

This happens before native package installation, after any pre-install hooks have run. The `dcli install` command also enables declared repositories before it runs `dnf install`. Repositories declared in a config are left enabled if you later remove them; dcli does not automatically run `dnf copr disable`. On non-dnf systems the setting is ignored so shared configurations remain portable.

### Flatpak

Install Flatpak and add Flathub if needed:

```bash
sudo pacman -S flatpak             # Arch
sudo apt install flatpak           # Debian/Ubuntu
sudo dnf install flatpak           # Fedora

flatpak remote-add --if-not-exists --user flathub \
  https://flathub.org/repo/flathub.flatpakrepo
```

Declare Flatpak packages with a prefix, an object, or a local file:

```yaml
packages:
  - firefox                               # native package
  - flatpak:com.spotify.Client            # prefix form
  - name: org.videolan.VLC                # object form
    type: flatpak
  - name: org.gnome.Calculator
    type: flatpak
    source: /path/to/Calculator.flatpakref
  - /path/to/app.flatpakref               # inferred from extension
```

Remote selection order:

1. Per-package `remote:`
2. Host-level `flatpak_remote`
3. Flatpak's configured remotes

```yaml
flatpak_remote: flathub

packages:
  - name: org.videolan.VLC
    type: flatpak
    remote: my-remote
```

Locale handling:

```yaml
flatpak_languages:
  - "*"        # all languages
  # - en
  # - de
```

Per-package `languages` are merged with the host-level setting. A local `.flatpak` bundle can only provide the locales built into it.

### Sequential module processing

Parallel mode (default) collects all packages and installs them together. Sequential mode processes modules in `enabled_modules` order, which is useful for repository setup and dependency ordering:

```yaml
module_processing: sequential
strict_package_order: false

enabled_modules:
  - cachyos-repo
  - gaming
  - development
```

For each module in sequential mode, dcli runs the pre-install hook, refreshes the package database if a hook ran, installs the module packages, runs the post-install hook, and then moves to the next module. After all modules it syncs dotfiles, services, and default applications.

`strict_package_order: true` installs packages one at a time in the exact order they appear in the module. This is slower and useful when package order matters or when debugging installs.

### Backups

Configuration backups are separate from system snapshots.

```yaml
config_backups:
  enabled: true
  max_backups: 5
```

```bash
dcli save-config
dcli restore-config
dcli restore-config <backup-name>
```

Configuration backups include the pointer config, active host file, modules, scripts, dotfiles, and state.

System snapshots use Timeshift or Snapper:

```yaml
system_backups:
  enabled: true
  backup_on_sync: true
  backup_on_update: true
  tool: timeshift
  snapper_config: root
  max_backups: 5
```

```bash
dcli backup
dcli backup list
dcli backup check
dcli backup delete <snapshot>
dcli restore
dcli restore <snapshot>
```

## Command reference

Global option:

```bash
dcli --json <command>    # JSON output for supported commands
dcli -j <command>
```

### Initialization and configuration

```bash
dcli init                       # YAML config
dcli init --adv                 # Lua config
dcli init --nix                 # Nix config files
dcli init --nix-init            # Install/link Nix and Home Manager
dcli init -b                    # Bootstrap from BlackDon's config
dcli status                     # Show config, sync, and service status
dcli validate                   # Validate config and modules
dcli validate --check-packages  # Also check package availability
dcli find <package>             # Find where a package is declared
dcli edit                       # Interactive config editor
dcli tui                        # Interactive TUI
dcli migrate --dry-run          # Preview legacy migration
dcli migrate                    # Migrate legacy layout
dcli self-update                # Update dcli itself
```

### Package commands

```bash
dcli install <package>          # Install and add to dcli management
dcli remove <package>           # Remove and untrack
dcli forget <package>           # Untrack without uninstalling
dcli search                     # Interactive package search (fzf)
dcli update                     # Update native packages, Flatpak, Nix
dcli update --check             # Preview updates and ask to continue
dcli update --check --json      # Machine-readable check, no prompt
dcli update --nvidia            # Check NVIDIA driver/kernel sync only
dcli update --check --nvidia    # Preview updates and check NVIDIA status
dcli update --no-backup
dcli update --no-hooks
dcli update --devel             # Update VCS packages
dcli update --no-nvidia         # Skip NVIDIA checks (Fedora)
dcli merge                      # Capture explicitly installed packages
dcli merge --dry-run
dcli merge --include-deps       # Capture dependencies in a separate module
dcli merge --services           # Capture enabled services
dcli merge --services --user    # Capture user services
dcli merge --defaults           # Capture default applications
```

`dcli install` adds a package to the dcli-managed declared packages. `dcli remove` uninstalls it and removes it from tracking. `dcli forget` stops tracking a package without uninstalling it, which is useful when a package you originally installed manually is now pulled in as a dependency. `dcli merge --include-deps` records dependencies in a separate module; this is optional because package managers already resolve dependencies and the module can be very large.

#### Checking for updates

`dcli update --check` lists available updates from the native package manager, Flatpak, and Nix without installing anything. When updates are found, it asks `Continue Update? [Y/n]`; answering `n` exits without changing the system. The normal update flags are preserved when you continue.

`dcli update --nvidia` runs only the NVIDIA driver/kernel sync check and exits. Combine it with `--check` to inspect both package updates and NVIDIA status in one pass.

```bash
dcli update --nvidia
dcli update --check --nvidia
```

```bash
dcli update --check
dcli update --check --json
```

With `--json`, dcli prints a machine-readable report and exits without prompting or updating. The report contains `package_manager`, `flatpak`, `nix`, and `total_updates`. The check uses read-only package-manager queries and may use cached metadata; the report notes where a source could not be checked. `nix` profile checks evaluate the latest flake outputs and can take a little longer. VCS-only changes enabled by `--devel` may not appear in the preview.

### Sync and modules

```bash
dcli sync                       # Apply the configuration
dcli sync --dry-run             # Preview changes
dcli sync --prune               # Remove packages no longer declared
dcli sync --force               # Skip confirmation prompts
dcli sync --no-backup           # Skip automatic config backup
dcli sync --no-hooks            # Skip post-install hooks
dcli sync --force-dotfiles      # Replace foreign dotfile links
dcli sync --auto-commit         # Commit changes after success

dcli module list
dcli module enable [name...]
dcli module enable --skip-sync
dcli module disable [name]
dcli module run-hook [name]
dcli module create <path> [--lua|--nix]
dcli module upload [name]
dcli module upload --git
dcli module download [name] [--category <category>]
```

### Service commands

```bash
dcli service list
dcli service enable [name]
dcli service disable [name]
dcli service show <name>
```

### Hooks

```bash
dcli hooks list
dcli hooks run <module> [--pre|--disable]
dcli hooks reset <module> [--pre|--disable]
dcli hooks skip <module> [--pre|--disable]
```

### Nix

```bash
dcli nix install                # Install Nix (and Home Manager if enabled)
dcli nix switch                 # Run home-manager switch (Home Manager mode)
dcli nix update                 # Update channels/flakes, then switch (Home Manager mode)
dcli nix search <query>         # Search nixpkgs
dcli nix status                 # Show Nix/Home Manager status
```

### Backups and repository

```bash
dcli save-config
dcli restore-config [backup]
dcli backup
dcli backup list
dcli backup check
dcli backup delete <snapshot>
dcli restore [snapshot]

dcli repo init
dcli repo clone
dcli repo push
dcli repo pull
dcli repo status
```

### Generation helpers and source builds

```bash
dcli generate hardware [--force]   # Generate hardware.lua
dcli generate service [--force]    # Generate service.lua
dcli generate storage [--force]    # Generate storage.lua
dcli generate util [--force]       # Generate util.lua

dcli source list
dcli source build [name]
dcli source rebuild [name]
dcli source remove <name>
dcli source status
```

Source builds are Arch-only and require `base-devel` and `makepkg`. See [docs/SOURCES.md](docs/SOURCES.md).

## Examples

### Gaming module

```yaml
# modules/gaming.yaml
description: Gaming packages and tools

packages:
  - steam
  - lutris
  - wine
  - gamemode
  - mangohud

services:
  enabled:
    - gamemode

post_install_hook: scripts/setup-gaming.sh
hook_behavior: ask
```

### Development module

```yaml
# modules/development.yaml
description: Development tools

packages:
  - git
  - neovim
  - rust
  - nodejs
  - docker
  - code

services:
  enabled:
    - docker

post_install_hook: scripts/setup-dev-env.sh
hook_behavior: once
```

### Media module

```yaml
# modules/media.yaml
description: Media production tools

packages:
  - ffmpeg
  - audacity
  - gimp
  - flatpak:com.obsproject.Studio
  - flatpak:org.kde.kdenlive

post_install_hook: scripts/setup-media.sh
```

### Window manager with dotfiles

```yaml
# modules/bdots-niri/module.yaml
description: Niri compositor with dotfiles

conflicts:
  - bdots-kde

dotfiles_sync: true

post_install_hook: scripts/install-niri-dotfiles.sh
hook_behavior: ask

package_files:
  - niri-packages.yaml
  - niri-themes.yaml
```

```text
modules/bdots-niri/
├── module.yaml
├── niri-packages.yaml
├── niri-themes.yaml
├── scripts/
│   └── install-niri-dotfiles.sh
└── dotfiles/
    ├── niri/
    ├── waybar/
    ├── mako/
    └── kitty/
```

```bash
dcli module enable bdots-niri
dcli sync
```

## Multi-machine setup

On the first machine:

```bash
dcli init
dcli repo init
dcli sync
dcli repo push
```

On another machine:

```bash
dcli repo clone
dcli sync
```

Typical workflow:

```bash
# On the desktop
dcli module enable gaming
dcli sync
dcli repo push

# On the laptop
dcli repo pull
dcli sync
```

Host-specific files let each machine keep its own package set while sharing modules. Keep the `host:` field in each host file consistent with the pointer config.

## Migration

Move from the legacy `packages/` layout to the current `hosts/` and `modules/` layout:

```bash
dcli migrate --dry-run
dcli migrate
```

Migration can:

- Move `packages/modules/` to `modules/`
- Move `packages/hosts/` to `hosts/`
- Move `packages/base.yaml` to `modules/base.yaml`
- Convert `config.yaml` to pointer form
- Create a full host configuration
- Create a backup before making changes

The old layout still works, so migration is optional.

## Troubleshooting

### `dcli: command not found`

```bash
hash -r
# restart the terminal, or check your PATH
```

### Build fails

```bash
source "$HOME/.cargo/env"
./install.sh
```

If the build still fails, check that the Rust toolchain is current:

```bash
rustup update
```

### Sync fails with package conflicts

Resolve the conflicting package with your package manager, then sync again:

```bash
sudo pacman -S <conflicting-package>   # Arch
sudo apt install <conflicting-package> # Debian/Ubuntu
sudo dnf install <conflicting-package> # Fedora
dcli sync
```

### TUI commands do not work

Install `fzf`:

```bash
sudo pacman -S fzf      # Arch
sudo apt install fzf    # Debian/Ubuntu
sudo dnf install fzf    # Fedora
```

### Backup commands fail

Install Timeshift or Snapper:

```bash
sudo pacman -S timeshift   # Arch
sudo apt install timeshift # Debian/Ubuntu
# Fedora: install from your preferred source or use Snapper
```

Then set `system_backups.tool` in the host config.

### Service operations fail with permissions

System services require root. `dcli sync` will prompt for `sudo` when needed, or run:

```bash
sudo dcli sync
```

User services require `services.scope: user` or `dcli merge --services --user`.

### Update check reports missing or incomplete data

- **pacman:** install `pacman-contrib` so `dcli update --check` can use `checkupdates`; otherwise it falls back to the cached pacman database.
- **apt:** run `sudo apt update` to refresh the package lists used by `apt list --upgradable`.
- **Flatpak:** make sure the configured remotes exist and are reachable.
- **Nix:** check `dcli nix status`, and make sure the experimental features and `nixpkgs` channel are configured as described in [Nix integration](#nix-integration).

### Nix-specific problems

See [Nix troubleshooting](#nix-troubleshooting).

## Documentation

- [Cheat sheet](docs/CHEAT-SHEET.md)
- [Lua host configuration](docs/LUA-HOSTS.md)
- [Lua modules](docs/LUA-MODULES.md)
- [Lua API reference](docs/DCLI-LUA-API.md)
- [Nix modules](docs/NIX-MODULES.md)
- [Directory modules](docs/DIRECTORY-MODULES.md)
- [Services](docs/SERVICES.md)
- [Building from source](docs/SOURCES.md)

## Contributing

Contributions, bug reports, and feature requests are welcome.

**Repository:** https://gitlab.com/theblackdon/dcli

## License

0BSD License. See [LICENSE](LICENSE).

## Credits

Special thanks to:

- **Alice Alysia** — https://gitlab.com/alicealysia
- **Ddubs** — https://gitlab.com/dwilliam62
- **Tyler Kelly** — https://gitlab.com/Zaney

Built with ❤️ for the Linux community.
