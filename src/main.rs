mod commands;
mod config;
mod module;
mod package;

use anyhow::Result;
use clap::{Parser, Subcommand};
use colored::*;

use config::ConfigPaths;

#[derive(Parser)]
#[command(name = "dcli")]
#[command(author, version, about = "A declarative package management CLI tool for Arch Linux", long_about = None)]
struct Cli {
    /// Output in JSON format (for programmatic use)
    #[arg(short, long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Show current configuration and sync status
    Status,

    /// Sync packages to match configuration
    Sync {
        /// Preview changes without applying
        #[arg(short, long)]
        dry_run: bool,

        /// Remove packages not in configuration
        #[arg(long)]
        prune: bool,

        /// Skip confirmation prompts
        #[arg(long)]
        force: bool,

        /// Skip automatic backup
        #[arg(long)]
        no_backup: bool,

        /// Skip post-install hooks
        #[arg(long)]
        no_hooks: bool,
    },

    /// Module management commands
    Module {
        #[command(subcommand)]
        action: ModuleAction,
    },

    /// Update system (respects version constraints)
    Update {
        /// Skip automatic backup
        #[arg(long)]
        no_backup: bool,
    },

    /// Add unmanaged installed packages to host config
    Merge {
        /// Preview packages that would be added
        #[arg(short, long)]
        dry_run: bool,
    },

    /// Version pinning commands
    Pin {
        /// Package name
        package: String,

        /// Version to pin (current if omitted)
        version: Option<String>,
    },

    /// Remove version constraint
    Unpin {
        /// Package name
        package: String,
    },

    /// Generate lockfile with current package versions
    Lock,

    /// Show version information for a package
    Versions {
        /// Package name
        package: String,
    },

    /// Show packages that don't match version constraints
    Outdated,

    /// Validate arch-config structure and modules
    Validate {
        /// Also check if packages exist in repos (slower)
        #[arg(long)]
        check_packages: bool,
    },
}

#[derive(Subcommand)]
enum ModuleAction {
    /// List all available modules
    List,

    /// Enable a module
    Enable {
        /// Module name or path
        name: Option<String>,
    },

    /// Disable a module
    Disable {
        /// Module name or path
        name: Option<String>,
    },
}

fn main() -> Result<()> {
    // Initialize logger
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let cli = Cli::parse();
    let paths = ConfigPaths::new()?;

    match cli.command {
        Commands::Status => {
            commands::status::run(&paths, cli.json)?;
        }
        Commands::Module { action } => match action {
            ModuleAction::List => {
                commands::module::list(&paths, cli.json)?;
            }
            ModuleAction::Enable { name } => {
                if let Some(name) = name {
                    commands::module::enable(&paths, &name, cli.json)?;
                } else {
                    commands::module::enable_interactive(&paths)?;
                }
            }
            ModuleAction::Disable { name } => {
                if let Some(name) = name {
                    commands::module::disable(&paths, &name, cli.json)?;
                } else {
                    commands::module::disable_interactive(&paths)?;
                }
            }
        },
        Commands::Update { no_backup } => {
            commands::update::run(&paths, no_backup)?;
        }
        Commands::Merge { dry_run } => {
            commands::merge::run(&paths, dry_run)?;
        }
        Commands::Sync {
            dry_run,
            prune,
            force,
            no_backup,
            no_hooks,
        } => {
            commands::sync::run(&paths, dry_run, prune, force, no_backup, no_hooks, cli.json)?;
        }
        Commands::Pin { package, version } => {
            commands::version::pin(&paths, &package, version.as_deref(), cli.json)?;
        }
        Commands::Unpin { package } => {
            commands::version::unpin(&paths, &package, cli.json)?;
        }
        Commands::Lock => {
            commands::version::lock(&paths, cli.json)?;
        }
        Commands::Versions { package } => {
            commands::version::versions(&paths, &package, cli.json)?;
        }
        Commands::Outdated => {
            commands::version::outdated(&paths, cli.json)?;
        }
        Commands::Validate { check_packages } => {
            commands::validate::run(&paths, check_packages, cli.json)?;
        }
    }

    Ok(())
}
