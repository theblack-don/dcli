use anyhow::{Context, Result};
use std::collections::HashMap;
use std::path::PathBuf;
use walkdir::WalkDir;

use crate::config::{ConfigPaths, PackageList};

/// Module manager for handling module operations
pub struct ModuleManager {
    paths: ConfigPaths,
}

impl ModuleManager {
    pub fn new(paths: ConfigPaths) -> Self {
        Self { paths }
    }

    /// List all available modules
    pub fn list_modules(&self) -> Result<Vec<ModuleInfo>> {
        let modules_dir = self.paths.modules_dir();
        if !modules_dir.exists() {
            return Ok(Vec::new());
        }

        let mut modules = Vec::new();

        for entry in WalkDir::new(&modules_dir)
            .max_depth(3)
            .follow_links(false)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
            .filter(|e| e.path().extension().map(|s| s == "yaml").unwrap_or(false))
        {
            let path = entry.path();
            let rel_path = path
                .strip_prefix(&modules_dir)
                .context("Failed to strip prefix")?;

            let module_name = rel_path
                .to_str()
                .context("Invalid UTF-8 in path")?
                .trim_end_matches(".yaml")
                .to_string();

            // Load module metadata
            let module_list = crate::config::load_package_list(path)?;
            let pkg_count = module_list.packages.len();

            modules.push(ModuleInfo {
                name: module_name,
                description: module_list.description,
                package_count: pkg_count,
                conflicts: module_list.conflicts,
                post_install_hook: module_list.post_install_hook,
            });
        }

        // Sort by name
        modules.sort_by(|a, b| a.name.cmp(&b.name));

        Ok(modules)
    }

    /// Resolve module name to full path (handles both short names and full paths)
    pub fn resolve_module_path(&self, module_input: &str) -> Result<String> {
        let modules_dir = self.paths.modules_dir();

        // Check for naming conflicts (file + directory with same base name)
        let base_name = module_input.split('/').next().unwrap();
        let file_path = modules_dir.join(format!("{}.yaml", base_name));
        let dir_path = modules_dir.join(base_name);

        if file_path.exists() && dir_path.exists() {
            anyhow::bail!(
                "Naming conflict: both '{}.yaml' and '{}/' exist. Please rename one.",
                base_name,
                base_name
            );
        }

        // If input contains /, treat as full relative path
        if module_input.contains('/') {
            let module_file = modules_dir.join(format!("{}.yaml", module_input));

            // Check nesting depth (warn if > 2 levels)
            let depth = module_input.matches('/').count();
            if depth > 1 {
                log::warn!(
                    "Module '{}' is nested deeper than recommended (max 2 levels)",
                    module_input
                );
            }

            if module_file.exists() {
                return Ok(module_input.to_string());
            } else {
                anyhow::bail!("Module '{}' not found at {:?}", module_input, module_file);
            }
        }

        // Search for module by name
        let mut found_modules = Vec::new();

        for entry in WalkDir::new(&modules_dir)
            .max_depth(3)
            .follow_links(false)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
        {
            let path = entry.path();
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
pub struct ModuleInfo {
    pub name: String,
    pub description: String,
    pub package_count: usize,
    pub conflicts: Vec<String>,
    pub post_install_hook: Option<String>,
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
