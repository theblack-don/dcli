use anyhow::{Context, Result};
use colored::*;
use std::process::{Command, Stdio};

use crate::config::ConfigPaths;

/// Run interactive package search with fzf and install selected packages
pub fn run(_paths: &ConfigPaths) -> Result<()> {
    // Check if fzf is installed
    if which::which("fzf").is_err() {
        anyhow::bail!("fzf is not installed. Please install fzf to use the search command.");
    }

    // Check for paru
    if which::which("paru").is_err() {
        anyhow::bail!("paru is not installed. Please install paru to use the search command.");
    }

    // Run: paru -Slq | fzf --multi --preview 'paru -Si {1}'
    let paru_list = Command::new("paru")
        .args(["-Slq"])
        .stdout(Stdio::piped())
        .spawn()
        .context("Failed to run paru -Slq")?;

    let fzf = Command::new("fzf")
        .args([
            "--multi",
            "--preview",
            "paru -Si {1}",
            "--preview-window=right:60%:wrap",
            "--header=→ Interactive package search\nℹ Use TAB to select multiple packages, ENTER to install",
            "--prompt=Search packages > ",
            "--height=100%",
            "--border=rounded",
            "--border-label= dcli search ",
            "--border-label-pos=2",
            "--color=border:blue,label:cyan",
        ])
        .stdin(paru_list.stdout.unwrap())
        .stdout(Stdio::piped())
        .spawn()
        .context("Failed to run fzf")?;

    let output = fzf.wait_with_output().context("Failed to wait for fzf")?;

    if !output.status.success() {
        println!("{} Search cancelled", "✗".yellow());
        return Ok(());
    }

    let selected = String::from_utf8(output.stdout)
        .context("Failed to parse fzf output")?
        .trim()
        .to_string();

    if selected.is_empty() {
        println!("{} No packages selected", "✗".yellow());
        return Ok(());
    }

    let packages: Vec<&str> = selected.lines().collect();

    println!();
    println!("{} Installing {} package(s)...", "→".blue(), packages.len());
    println!();

    // Install each package using dcli install
    let mut installed_count = 0;
    let mut failed_count = 0;

    for package in &packages {
        println!("{} Installing: {}", "→".blue(), package.green());

        let status = Command::new("dcli")
            .args(["install", package])
            .status()
            .context(format!("Failed to install package: {}", package))?;

        if status.success() {
            installed_count += 1;
        } else {
            failed_count += 1;
            eprintln!("{} Failed to install: {}", "✗".red(), package);
            if packages.len() > 1 {
                eprintln!("{} Continuing with remaining packages...", "→".yellow());
            }
        }
    }

    println!();
    if installed_count > 0 {
        println!(
            "{} Successfully installed {} package(s)",
            "✓".green(),
            installed_count
        );
    }
    if failed_count > 0 {
        println!(
            "{} {} package(s) failed or were cancelled",
            "✗".yellow(),
            failed_count
        );
    }

    Ok(())
}
