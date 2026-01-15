use colored::*;
use indicatif::{ProgressBar, ProgressStyle};
use std::time::Duration;

/// Create a dot-style spinner for indeterminate operations
pub fn create_spinner(message: &str) -> ProgressBar {
    let spinner = ProgressBar::new_spinner();
    spinner.set_style(
        ProgressStyle::default_spinner()
            .tick_strings(&["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"])
            .template("{spinner:.blue} {msg}")
            .unwrap(),
    );
    spinner.set_message(message.to_string());
    spinner
}

/// Creates a detailed progress display for module processing
pub struct DetailedProgress {
    package_bar: ProgressBar,
    spinner: ProgressBar,
    failed: Vec<String>,
}

impl DetailedProgress {
    pub fn new(
        module_name: &str,
        module_num: usize,
        total_modules: usize,
        total_packages: u64,
    ) -> Self {
        // Header separator
        let header = format!(
            "\n━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━\n Module: {} ({}/{})\n━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━",
            module_name.cyan().bold(),
            module_num,
            total_modules
        );
        println!("{}", header);

        // Single package progress bar that updates in place
        let package_bar = ProgressBar::new(total_packages);
        package_bar.set_style(
            ProgressStyle::default_bar()
                .template(" [{bar:30.cyan/blue}] {pos}/{len} {msg}")
                .unwrap()
                .progress_chars("█▓░"),
        );

        // Spinner for current package (separate, non-multi)
        let spinner = ProgressBar::new_spinner();
        spinner.set_style(
            ProgressStyle::default_spinner()
                .tick_strings(&["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"])
                .template(" {spinner:.cyan} {msg}")
                .unwrap(),
        );
        spinner.enable_steady_tick(Duration::from_millis(100));

        Self {
            package_bar,
            spinner,
            failed: Vec::new(),
        }
    }

    pub fn set_current_package(&mut self, package_name: &str) {
        // Clear the spinner first to avoid getting stuck
        self.spinner.finish_and_clear();

        // Create a new spinner for this package
        self.spinner = ProgressBar::new_spinner();
        self.spinner.set_style(
            ProgressStyle::default_spinner()
                .tick_strings(&["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"])
                .template(" {spinner:.cyan} {msg}")
                .unwrap(),
        );
        self.spinner
            .set_message(format!("Installing {}...", package_name.cyan()));
        self.spinner.enable_steady_tick(Duration::from_millis(100));
    }

    pub fn package_completed(&mut self, package_name: &str, _duration_secs: f64, success: bool) {
        // Stop and clear the spinner immediately when package completes
        self.spinner.finish_and_clear();

        let status = if success {
            format!("✓ {}", package_name.green())
        } else {
            format!("✗ {}", package_name.red())
        };

        self.package_bar.set_message(status.clone());
        self.package_bar.inc(1);

        // Only track failures
        if !success {
            let failure_entry = format!("✗ {} (failed)", package_name.red());
            self.failed.push(failure_entry);
        }
    }

    pub fn finish(&self, _module_name: &str) {
        self.spinner.finish_and_clear();
        self.package_bar.finish_and_clear();

        // Only show failures if any occurred
        if !self.failed.is_empty() {
            println!("\n {} Failed packages:", "✗".red());
            for entry in &self.failed {
                println!("  {}", entry);
            }
        }

        println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━\n");
    }
}
