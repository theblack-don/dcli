use anyhow::{Context, Result};
use walkdir::WalkDir;

use crate::config::ConfigPaths;

/// Module manager for handling module operations
pub struct ModuleManager {
    paths: ConfigPaths,
}

impl ModuleManager {
    pub fn new(paths: ConfigPaths) -> Self {
        Self { paths }
    }

    /// List all available modules (handles both legacy and directory formats)
    pub fn list_modules(&self) -> Result<Vec<ModuleInfo>> {
        let modules_dir = self.paths.modules_dir();
        if !modules_dir.exists() {
            return Ok(Vec::new());
        }

        let mut modules = Vec::new();
        let mut seen_names = std::collections::HashSet::new();

        // First, collect all directory modules to know which files to skip
        let mut dir_module_paths = std::collections::HashSet::new();
        for entry in WalkDir::new(&modules_dir)
            .max_depth(3)
            .follow_links(false)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_dir())
        {
            let path = entry.path();
            if path == modules_dir {
                continue;
            }
            if path.join("module.yaml").exists() {
                dir_module_paths.insert(path.to_path_buf());
            }
        }

        // Find all legacy YAML files
        for entry in WalkDir::new(&modules_dir)
            .max_depth(3)
            .follow_links(false)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
            .filter(|e| e.path().extension().map(|s| s == "yaml").unwrap_or(false))
        {
            let path = entry.path();

            // Skip module.yaml files (they're part of directory modules)
            if path.file_name() == Some(std::ffi::OsStr::new("module.yaml")) {
                continue;
            }

            // Skip files that are inside directory modules
            let mut is_inside_dir_module = false;
            for dir_module in &dir_module_paths {
                if path.starts_with(dir_module) {
                    is_inside_dir_module = true;
                    break;
                }
            }
            if is_inside_dir_module {
                continue;
            }

            let rel_path = path
                .strip_prefix(&modules_dir)
                .context("Failed to strip prefix")?;

            let module_name = rel_path
                .to_str()
                .context("Invalid UTF-8 in path")?
                .trim_end_matches(".yaml")
                .to_string();

            // Load module using new loader
            let module = crate::config::load_module(path)?;
            let pkg_count = module.packages().len();

            modules.push(ModuleInfo {
                name: module_name.clone(),
                description: module.description().to_string(),
                package_count: pkg_count,
                conflicts: module.conflicts().to_vec(),
                post_install_hook: module.post_install_hook().map(|s| s.to_string()),
                is_directory: module.is_directory(),
            });

            seen_names.insert(module_name);
        }

        // Find all directory modules
        for entry in WalkDir::new(&modules_dir)
            .max_depth(3)
            .follow_links(false)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_dir())
        {
            let path = entry.path();

            // Skip the modules_dir itself
            if path == modules_dir {
                continue;
            }

            // Check if this directory contains a module.yaml
            let module_yaml = path.join("module.yaml");
            if !module_yaml.exists() {
                continue;
            }

            let rel_path = path
                .strip_prefix(&modules_dir)
                .context("Failed to strip prefix")?;

            let module_name = rel_path
                .to_str()
                .context("Invalid UTF-8 in path")?
                .to_string();

            // Skip if we already have a legacy module with this name
            if seen_names.contains(&module_name) {
                log::warn!(
                    "Skipping directory module '{}' - conflicts with legacy module",
                    module_name
                );
                continue;
            }

            // Load directory module
            let module = crate::config::load_module(path)?;
            let pkg_count = module.packages().len();

            modules.push(ModuleInfo {
                name: module_name.clone(),
                description: module.description().to_string(),
                package_count: pkg_count,
                conflicts: module.conflicts().to_vec(),
                post_install_hook: module.post_install_hook().map(|s| s.to_string()),
                is_directory: module.is_directory(),
            });

            seen_names.insert(module_name);
        }

        // Sort by name
        modules.sort_by(|a, b| a.name.cmp(&b.name));

        Ok(modules)
    }

    /// Resolve module name to full path (handles both short names, full paths, and directory modules)
    pub fn resolve_module_path(&self, module_input: &str) -> Result<String> {
        let modules_dir = self.paths.modules_dir();

        // Check for naming conflicts (file + directory with same base name)
        let base_name = module_input.split('/').next().unwrap();
        let file_path = modules_dir.join(format!("{}.yaml", base_name));
        let dir_path = modules_dir.join(base_name);

        if file_path.exists() && dir_path.exists() && dir_path.join("module.yaml").exists() {
            anyhow::bail!(
                "Naming conflict: both '{}.yaml' and '{}/' exist. Please rename one.",
                base_name,
                base_name
            );
        }

        // If input contains /, treat as full relative path
        if module_input.contains('/') {
            let module_file = modules_dir.join(format!("{}.yaml", module_input));
            let module_dir = modules_dir.join(module_input);

            // Check nesting depth (warn if > 2 levels)
            let depth = module_input.matches('/').count();
            if depth > 1 {
                log::warn!(
                    "Module '{}' is nested deeper than recommended (max 2 levels)",
                    module_input
                );
            }

            // Prefer directory module over file
            if module_dir.exists() && module_dir.join("module.yaml").exists() {
                return Ok(module_input.to_string());
            } else if module_file.exists() {
                return Ok(module_input.to_string());
            } else {
                anyhow::bail!(
                    "Module '{}' not found at {:?} or {:?}",
                    module_input,
                    module_file,
                    module_dir
                );
            }
        }

        // Search for module by name (files and directories)
        let mut found_modules = Vec::new();

        // Search for legacy file modules
        for entry in WalkDir::new(&modules_dir)
            .max_depth(3)
            .follow_links(false)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
        {
            let path = entry.path();

            // Skip module.yaml files (they're part of directory modules)
            if path.file_name() == Some(std::ffi::OsStr::new("module.yaml")) {
                continue;
            }

            if path.file_stem().and_then(|s| s.to_str()) == Some(module_input)
                && path.extension().map(|s| s == "yaml").unwrap_or(false)
            {
                let rel_path = path
                    .strip_prefix(&modules_dir)
                    .context("Failed to strip prefix")?;
                let module_path = rel_path
                    .to_str()
                    .context("Invalid UTF-8")?
                    .trim_end_matches(".yaml");
                found_modules.push(module_path.to_string());
            }
        }

        // Search for directory modules
        for entry in WalkDir::new(&modules_dir)
            .max_depth(3)
            .follow_links(false)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_dir())
        {
            let path = entry.path();

            if path == modules_dir {
                continue;
            }

            // Check if it's a directory module
            if !path.join("module.yaml").exists() {
                continue;
            }

            if path.file_name().and_then(|s| s.to_str()) == Some(module_input) {
                let rel_path = path
                    .strip_prefix(&modules_dir)
                    .context("Failed to strip prefix")?;
                let module_path = rel_path.to_str().context("Invalid UTF-8")?;
                found_modules.push(module_path.to_string());
            }
        }

        match found_modules.len() {
            0 => anyhow::bail!(
                "Module '{}' not found. Run 'dcli module list' to see available modules.",
                module_input
            ),
            1 => Ok(found_modules[0].clone()),
            _ => {
                let mut err_msg = format!("Multiple modules found with name '{}':\n", module_input);
                for m in &found_modules {
                    err_msg.push_str(&format!("  - {}\n", m));
                }
                err_msg.push_str(&format!(
                    "Please specify the full path (e.g., 'dcli module enable {}')",
                    found_modules[0]
                ));
                anyhow::bail!(err_msg);
            }
        }
    }

    /// Check if a module conflicts with any enabled modules
    pub fn check_conflicts(
        &self,
        module_name: &str,
        enabled_modules: &[String],
    ) -> Result<Vec<String>> {
        let module_file = self.paths.module_file(module_name);
        if !module_file.exists() {
            return Ok(Vec::new());
        }

        let module_list = crate::config::load_package_list(&module_file)?;
        let mut conflicts = Vec::new();

        for conflict in &module_list.conflicts {
            if enabled_modules.contains(conflict) {
                conflicts.push(conflict.clone());
            }
        }

        Ok(conflicts)
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ModuleInfo {
    pub name: String,
    pub description: String,
    pub package_count: usize,
    pub conflicts: Vec<String>,
    pub post_install_hook: Option<String>,
    pub is_directory: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_module_manager_creation() {
        let paths = ConfigPaths::default();
        let _manager = ModuleManager::new(paths);
    }
}
