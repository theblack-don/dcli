use anyhow::{Context, Result, anyhow};
use serde::{Deserialize, Serialize};
use std::process::Command;
use std::path::Path;
use std::fs;
use colored::Colorize;
use log::{debug, warn, info};
use chrono::{DateTime, Utc};

/// Represents the state of a systemd service
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceState {
    /// Service is enabled (starts on boot)
    Enabled,
    /// Service is disabled (does not start on boot)
    Disabled,
    /// Service is masked (cannot be started)
    Masked,
    /// Service state is unknown or indeterminate
    Unknown,
}

impl ServiceState {
    pub fn is_enabled(&self) -> bool {
        matches!(self, ServiceState::Enabled)
    }

    pub fn is_disabled(&self) -> bool {
        matches!(self, ServiceState::Disabled)
    }
}

/// Represents the running state of a systemd service
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceActiveState {
    /// Service is currently running
    Active,
    /// Service is not running
    Inactive,
    /// Service failed to start
    Failed,
    /// Service state is unknown
    Unknown,
}

/// Information about a service's current state
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceInfo {
    pub name: String,
    pub enabled_state: ServiceState,
    pub active_state: ServiceActiveState,
}

/// State tracking for services (persisted to services-state.yaml)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServicesState {
    /// Timestamp when this state was last updated
    #[serde(default = "Utc::now")]
    pub last_updated: DateTime<Utc>,

    /// Services that are currently enabled by dcli
    #[serde(default)]
    pub enabled_services: Vec<String>,

    /// Services that are currently disabled by dcli
    #[serde(default)]
    pub disabled_services: Vec<String>,
}

impl Default for ServicesState {
    fn default() -> Self {
        Self {
            last_updated: Utc::now(),
            enabled_services: Vec::new(),
            disabled_services: Vec::new(),
        }
    }
}

/// Report of service sync operations
#[derive(Debug, Clone)]
pub struct ServicesSyncReport {
    pub services_enabled: Vec<String>,
    pub services_disabled: Vec<String>,
    pub services_started: Vec<String>,
    pub services_stopped: Vec<String>,
    pub errors: Vec<ServiceError>,
}

impl ServicesSyncReport {
    pub fn new() -> Self {
        Self {
            services_enabled: Vec::new(),
            services_disabled: Vec::new(),
            services_started: Vec::new(),
            services_stopped: Vec::new(),
            errors: Vec::new(),
        }
    }

    pub fn has_changes(&self) -> bool {
        !self.services_enabled.is_empty()
            || !self.services_disabled.is_empty()
            || !self.services_started.is_empty()
            || !self.services_stopped.is_empty()
    }

    pub fn has_errors(&self) -> bool {
        !self.errors.is_empty()
    }
}

/// Error information for service operations
#[derive(Debug, Clone)]
pub struct ServiceError {
    pub service_name: String,
    pub operation: String,
    pub error: String,
}

/// Service manager for systemd operations
pub struct ServiceManager;

impl ServiceManager {
    /// Get the enabled/disabled state of a service
    pub fn get_service_state(service: &str) -> Result<ServiceState> {
        debug!("Checking enabled state for service: {}", service);

        let output = Command::new("systemctl")
            .args(["is-enabled", service])
            .output()
            .context(format!("Failed to check if service {} is enabled", service))?;

        let state_str = String::from_utf8_lossy(&output.stdout).trim().to_string();

        let state = match state_str.as_str() {
            "enabled" | "enabled-runtime" | "static" | "indirect" => ServiceState::Enabled,
            "disabled" => ServiceState::Disabled,
            "masked" | "masked-runtime" => ServiceState::Masked,
            _ => ServiceState::Unknown,
        };

        debug!("Service {} enabled state: {:?} (raw: {})", service, state, state_str);
        Ok(state)
    }

    /// Get the active/running state of a service
    pub fn get_active_state(service: &str) -> Result<ServiceActiveState> {
        debug!("Checking active state for service: {}", service);

        let output = Command::new("systemctl")
            .args(["is-active", service])
            .output()
            .context(format!("Failed to check if service {} is active", service))?;

        let state_str = String::from_utf8_lossy(&output.stdout).trim().to_string();

        let state = match state_str.as_str() {
            "active" => ServiceActiveState::Active,
            "inactive" => ServiceActiveState::Inactive,
            "failed" => ServiceActiveState::Failed,
            _ => ServiceActiveState::Unknown,
        };

        debug!("Service {} active state: {:?}", service, state);
        Ok(state)
    }

    /// Get full information about a service
    pub fn get_service_info(service: &str) -> Result<ServiceInfo> {
        Ok(ServiceInfo {
            name: service.to_string(),
            enabled_state: Self::get_service_state(service)?,
            active_state: Self::get_active_state(service)?,
        })
    }

    /// Check if a service exists on the system
    pub fn service_exists(service: &str) -> bool {
        debug!("Checking if service exists: {}", service);

        let output = Command::new("systemctl")
            .args(["list-unit-files", "--type=service", "--no-pager", "--no-legend"])
            .output();

        if let Ok(output) = output {
            let output_str = String::from_utf8_lossy(&output.stdout);
            // Check for exact service name match (with or without .service suffix)
            let service_with_suffix = if service.ends_with(".service") {
                service.to_string()
            } else {
                format!("{}.service", service)
            };

            let exists = output_str.lines().any(|line| {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if let Some(name) = parts.first() {
                    *name == service_with_suffix || *name == service
                } else {
                    false
                }
            });

            debug!("Service {} exists: {}", service, exists);
            exists
        } else {
            warn!("Failed to check if service {} exists", service);
            false
        }
    }

    /// Validate a service name (prevent command injection)
    pub fn validate_service_name(service: &str) -> Result<()> {
        // Service names should only contain alphanumeric, dash, underscore, dot, @
        if service.is_empty() {
            return Err(anyhow!("Service name cannot be empty"));
        }

        if !service.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_' || c == '.' || c == '@') {
            return Err(anyhow!(
                "Invalid service name '{}': service names can only contain alphanumeric characters, dashes, underscores, dots, and @",
                service
            ));
        }

        Ok(())
    }

    /// Enable a service (does not start it)
    pub fn enable_service(service: &str) -> Result<()> {
        Self::validate_service_name(service)?;

        info!("Enabling service: {}", service);

        let status = Command::new("systemctl")
            .args(["enable", service])
            .status()
            .context(format!("Failed to enable service {}", service))?;

        if !status.success() {
            return Err(anyhow!("Failed to enable service {}", service));
        }

        Ok(())
    }

    /// Disable a service (does not stop it)
    pub fn disable_service(service: &str) -> Result<()> {
        Self::validate_service_name(service)?;

        info!("Disabling service: {}", service);

        let status = Command::new("systemctl")
            .args(["disable", service])
            .status()
            .context(format!("Failed to disable service {}", service))?;

        if !status.success() {
            return Err(anyhow!("Failed to disable service {}", service));
        }

        Ok(())
    }

    /// Start a service
    pub fn start_service(service: &str) -> Result<()> {
        Self::validate_service_name(service)?;

        info!("Starting service: {}", service);

        let status = Command::new("systemctl")
            .args(["start", service])
            .status()
            .context(format!("Failed to start service {}", service))?;

        if !status.success() {
            return Err(anyhow!("Failed to start service {}", service));
        }

        Ok(())
    }

    /// Stop a service
    pub fn stop_service(service: &str) -> Result<()> {
        Self::validate_service_name(service)?;

        info!("Stopping service: {}", service);

        let status = Command::new("systemctl")
            .args(["stop", service])
            .status()
            .context(format!("Failed to stop service {}", service))?;

        if !status.success() {
            return Err(anyhow!("Failed to stop service {}", service));
        }

        Ok(())
    }

    /// Get list of all currently enabled services on the system
    pub fn get_all_enabled_services() -> Result<Vec<String>> {
        debug!("Getting all enabled services");

        let output = Command::new("systemctl")
            .args(["list-unit-files", "--type=service", "--state=enabled", "--no-pager", "--no-legend"])
            .output()
            .context("Failed to get enabled services")?;

        let output_str = String::from_utf8_lossy(&output.stdout);
        let services: Vec<String> = output_str
            .lines()
            .filter_map(|line| {
                let parts: Vec<&str> = line.split_whitespace().collect();
                parts.first().map(|s| {
                    // Remove .service suffix if present
                    s.trim_end_matches(".service").to_string()
                })
            })
            .collect();

        debug!("Found {} enabled services", services.len());
        Ok(services)
    }

    /// Sync services based on configuration
    /// This is the main function that orchestrates service changes
    pub fn sync_services(
        enabled_services: &[String],
        disabled_services: &[String],
        previous_state: &ServicesState,
    ) -> Result<ServicesSyncReport> {
        let mut report = ServicesSyncReport::new();

        // Check if services configuration has changed
        let enabled_changed = enabled_services != previous_state.enabled_services.as_slice();
        let disabled_changed = disabled_services != previous_state.disabled_services.as_slice();

        // Skip sync if nothing has changed
        if !enabled_changed && !disabled_changed {
            println!("{} Services already in sync", "✓".green());
            debug!("Services configuration unchanged, skipping sync");
            return Ok(report);
        }

        println!("{}", "Syncing services...".bold());

        // Validate all service names first
        for service in enabled_services.iter().chain(disabled_services.iter()) {
            if let Err(e) = Self::validate_service_name(service) {
                report.errors.push(ServiceError {
                    service_name: service.clone(),
                    operation: "validate".to_string(),
                    error: e.to_string(),
                });
            }
        }

        // Check for conflicts (service in both enabled and disabled)
        for service in enabled_services {
            if disabled_services.contains(service) {
                warn!("Service {} is in both enabled and disabled lists, skipping", service);
                report.errors.push(ServiceError {
                    service_name: service.clone(),
                    operation: "validate".to_string(),
                    error: "Service is in both enabled and disabled lists".to_string(),
                });
            }
        }

        // Process services to enable
        for service in enabled_services {
            // Skip if there were validation errors for this service
            if report.errors.iter().any(|e| e.service_name == *service) {
                continue;
            }

            // Check if service exists
            if !Self::service_exists(service) {
                warn!("Service {} does not exist on system, skipping", service);
                report.errors.push(ServiceError {
                    service_name: service.clone(),
                    operation: "check_exists".to_string(),
                    error: "Service does not exist on system".to_string(),
                });
                continue;
            }

            // Get current state
            let current_state = match Self::get_service_state(service) {
                Ok(state) => state,
                Err(e) => {
                    report.errors.push(ServiceError {
                        service_name: service.clone(),
                        operation: "get_state".to_string(),
                        error: e.to_string(),
                    });
                    continue;
                }
            };

            // Enable if not already enabled
            if !current_state.is_enabled() {
                match Self::enable_service(service) {
                    Ok(_) => {
                        println!("  {} {}", "✓".green(), format!("Enabled {}", service).green());
                        report.services_enabled.push(service.clone());
                    }
                    Err(e) => {
                        eprintln!("  {} {}: {}", "✗".red(), format!("Failed to enable {}", service).red(), e);
                        report.errors.push(ServiceError {
                            service_name: service.clone(),
                            operation: "enable".to_string(),
                            error: e.to_string(),
                        });
                        continue;
                    }
                }
            }

            // Start if not already active
            let active_state = match Self::get_active_state(service) {
                Ok(state) => state,
                Err(e) => {
                    report.errors.push(ServiceError {
                        service_name: service.clone(),
                        operation: "get_active_state".to_string(),
                        error: e.to_string(),
                    });
                    continue;
                }
            };

            if active_state != ServiceActiveState::Active {
                match Self::start_service(service) {
                    Ok(_) => {
                        println!("  {} {}", "✓".green(), format!("Started {}", service).green());
                        report.services_started.push(service.clone());
                    }
                    Err(e) => {
                        eprintln!("  {} {}: {}", "✗".red(), format!("Failed to start {}", service).red(), e);
                        report.errors.push(ServiceError {
                            service_name: service.clone(),
                            operation: "start".to_string(),
                            error: e.to_string(),
                        });
                    }
                }
            }
        }

        // Process services to disable
        for service in disabled_services {
            // Skip if there were validation errors for this service
            if report.errors.iter().any(|e| e.service_name == *service) {
                continue;
            }

            // Check if service exists
            if !Self::service_exists(service) {
                warn!("Service {} does not exist on system, skipping", service);
                report.errors.push(ServiceError {
                    service_name: service.clone(),
                    operation: "check_exists".to_string(),
                    error: "Service does not exist on system".to_string(),
                });
                continue;
            }

            // Get current state
            let current_state = match Self::get_service_state(service) {
                Ok(state) => state,
                Err(e) => {
                    report.errors.push(ServiceError {
                        service_name: service.clone(),
                        operation: "get_state".to_string(),
                        error: e.to_string(),
                    });
                    continue;
                }
            };

            // Stop if currently active
            let active_state = match Self::get_active_state(service) {
                Ok(state) => state,
                Err(e) => {
                    report.errors.push(ServiceError {
                        service_name: service.clone(),
                        operation: "get_active_state".to_string(),
                        error: e.to_string(),
                    });
                    continue;
                }
            };

            if active_state == ServiceActiveState::Active {
                match Self::stop_service(service) {
                    Ok(_) => {
                        println!("  {} {}", "✓".green(), format!("Stopped {}", service).green());
                        report.services_stopped.push(service.clone());
                    }
                    Err(e) => {
                        eprintln!("  {} {}: {}", "✗".red(), format!("Failed to stop {}", service).red(), e);
                        report.errors.push(ServiceError {
                            service_name: service.clone(),
                            operation: "stop".to_string(),
                            error: e.to_string(),
                        });
                        continue;
                    }
                }
            }

            // Disable if currently enabled
            if current_state.is_enabled() {
                match Self::disable_service(service) {
                    Ok(_) => {
                        println!("  {} {}", "✓".green(), format!("Disabled {}", service).green());
                        report.services_disabled.push(service.clone());
                    }
                    Err(e) => {
                        eprintln!("  {} {}: {}", "✗".red(), format!("Failed to disable {}", service).red(), e);
                        report.errors.push(ServiceError {
                            service_name: service.clone(),
                            operation: "disable".to_string(),
                            error: e.to_string(),
                        });
                    }
                }
            }
        }

        // Print summary
        if report.has_changes() {
            println!();
            if !report.services_enabled.is_empty() {
                println!("Services enabled: {}", report.services_enabled.len());
            }
            if !report.services_disabled.is_empty() {
                println!("Services disabled: {}", report.services_disabled.len());
            }
            if !report.services_started.is_empty() {
                println!("Services started: {}", report.services_started.len());
            }
            if !report.services_stopped.is_empty() {
                println!("Services stopped: {}", report.services_stopped.len());
            }
        } else {
            println!("  No service changes needed");
        }

        if !report.errors.is_empty() {
            println!();
            eprintln!("{}: {} service operations failed", "Warning".yellow(), report.errors.len());
        }

        Ok(report)
    }
}

/// Load services state from YAML file
pub fn load_services_state(state_file: &Path) -> Result<ServicesState> {
    if !state_file.exists() {
        debug!("Services state file does not exist, returning default state");
        return Ok(ServicesState::default());
    }

    let content = fs::read_to_string(state_file)
        .context(format!("Failed to read services state file: {:?}", state_file))?;

    let state: ServicesState = serde_yaml::from_str(&content)
        .context("Failed to parse services state YAML")?;

    debug!("Loaded services state from {:?}", state_file);
    Ok(state)
}

/// Save services state to YAML file
pub fn save_services_state(state_file: &Path, state: &ServicesState) -> Result<()> {
    // Create parent directory if it doesn't exist
    if let Some(parent) = state_file.parent() {
        fs::create_dir_all(parent)
            .context(format!("Failed to create state directory: {:?}", parent))?;
    }

    let yaml = serde_yaml::to_string(state)
        .context("Failed to serialize services state to YAML")?;

    fs::write(state_file, yaml)
        .context(format!("Failed to write services state file: {:?}", state_file))?;

    debug!("Saved services state to {:?}", state_file);
    Ok(())
}

/// Create updated services state from sync report
pub fn create_updated_state(
    enabled_services: &[String],
    disabled_services: &[String],
) -> ServicesState {
    ServicesState {
        last_updated: Utc::now(),
        enabled_services: enabled_services.to_vec(),
        disabled_services: disabled_services.to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_service_name() {
        assert!(ServiceManager::validate_service_name("sshd").is_ok());
        assert!(ServiceManager::validate_service_name("NetworkManager").is_ok());
        assert!(ServiceManager::validate_service_name("getty@tty1").is_ok());
        assert!(ServiceManager::validate_service_name("bluetooth.service").is_ok());

        assert!(ServiceManager::validate_service_name("").is_err());
        assert!(ServiceManager::validate_service_name("service; rm -rf /").is_err());
        assert!(ServiceManager::validate_service_name("service && malicious").is_err());
    }

    #[test]
    fn test_service_state_methods() {
        assert!(ServiceState::Enabled.is_enabled());
        assert!(!ServiceState::Disabled.is_enabled());

        assert!(ServiceState::Disabled.is_disabled());
        assert!(!ServiceState::Enabled.is_disabled());
    }
}
