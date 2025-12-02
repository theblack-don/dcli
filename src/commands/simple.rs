use anyhow::Result;
use colored::*;
use std::process::Command;

/// Install a package using pacman
pub fn install(package: &str) -> Result<()> {
    println!("{} Installing package: {}", "→".blue(), package.green());

    let status = Command::new("sudo")
        .args(["pacman", "-S", package])
        .status()?;

    if status.success() {
        println!("{} Package installed successfully", "✓".green());
        Ok(())
    } else {
        anyhow::bail!("Failed to install package: {}", package);
    }
}

/// Remove a package using pacman
pub fn remove(package: &str) -> Result<()> {
    println!("{} Removing package: {}", "→".blue(), package.yellow());

    let status = Command::new("sudo")
        .args(["pacman", "-R", package])
        .status()?;

    if status.success() {
        println!("{} Package removed successfully", "✓".green());
        Ok(())
    } else {
        anyhow::bail!("Failed to remove package: {}", package);
    }
}

/// Search for a package using AUR helper
pub fn search(package: &str) -> Result<()> {
    // Detect AUR helper
    let aur_helper = if which::which("paru").is_ok() {
        "paru"
    } else if which::which("yay").is_ok() {
        "yay"
    } else {
        anyhow::bail!("No AUR helper found. Please install paru or yay.");
    };

    println!("{} Searching for package: {}", "→".blue(), package.cyan());
    println!("{} Using AUR helper: {}", "→".blue(), aur_helper.green());
    println!();

    let status = Command::new(aur_helper)
        .arg(package)
        .status()?;

    if !status.success() {
        anyhow::bail!("Search failed");
    }

    Ok(())
}
