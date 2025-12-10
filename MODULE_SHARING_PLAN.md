# Plan: Module Sharing System for dcli

## Executive Summary

Add `dcli module upload` and `dcli module download` commands to enable sharing modules through a centralized git repository hosted at `github.com/theblackdon/dcli-modules`. Users can upload modules directly (with git credentials) and download community modules with a disclaimer about unreviewed content.

## Current State Analysis

### Module System
- **Location:** Modules stored in `~/.config/arch-config/modules/`
- **Two formats supported:**
  - Legacy: Single YAML file (`module-name.yaml`)
  - Directory: Folder with `module.yaml` manifest + package files + optional scripts/dotfiles
- **TUI:** Uses `fzf` for interactive selection (already implemented in enable/disable)
- **Structure:** Supports categorization with `/` separator (e.g., `window-managers/hyprland`)
- **Key files:** `/home/don/dcli/src/commands/module.rs`, `/home/don/dcli/src/module/mod.rs`

### Repository Integration
- **Git wrapper:** dcli shells out to git CLI via `run_git_command()` pattern
- **Existing commands:** `repo init`, `repo clone`, `repo push`, `repo pull`, `repo status`
- **Implementation:** `/home/don/dcli/src/commands/repo.rs`

## Finalized Design Decisions

### 1. Repository Architecture
- **Location:** `https://github.com/theblackdon/dcli-modules.git` (under theblackdon account)
- **Upload model:** Direct push access for contributors (simpler, faster)
- **Download disclaimer:** Show warning that modules are community-contributed and unreviewed

Structure:
```
dcli-modules/
├── modules/
│   ├── window-managers/
│   ├── desktop-environments/
│   ├── development/
│   ├── gaming/
│   ├── media/
│   ├── productivity/
│   ├── system/
│   ├── networking/
│   ├── tools/
│   ├── packages/
│   └── other/
├── README.md
├── CONTRIBUTING.md
└── LICENSE
```

### 2. Standard Categories
- `window-managers/`
- `desktop-environments/`
- `development/`
- `gaming/`
- `media/`
- `productivity/`
- `system/`
- `networking/`
- `tools/`
- `packages/`
- `other/`

### 3. Module Metadata Requirements

**MANDATORY fields for upload:**
- `description` (non-empty string)
- `author` (GitHub/GitLab username)
- `version` (semantic versioning format)

**Optional fields:**
- `tags` (array of strings for searchability)
- `license` (identifier like "MIT", "GPL-3.0")
- `upstream_url` (link to project documentation)

Enhanced module.yaml:
```yaml
description: "Hyprland tiling Wayland compositor with animations"
author: "blackdon"           # REQUIRED
version: "1.0.0"             # REQUIRED (semver)
tags:                        # Optional
  - wayland
  - compositor
  - tiling
license: "MIT"               # Optional
upstream_url: "https://hyprland.org"  # Optional
conflicts:
  - i3
  - sway
packages: []
post_install_hook: "scripts/setup.sh"
```

### 4. Versioning Strategy
- **Latest only:** Always use the most recent version
- Future enhancement: Support version pinning

### 5. Safety & Disclaimer
Display warning on first download:
```
⚠️  COMMUNITY MODULES DISCLAIMER
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
These modules are community-contributed and NOT REVIEWED.
Always inspect module contents before enabling.
Use at your own risk.

Continue? [y/N]
```

## Implementation Plan

### Phase 1: Module Metadata Enhancement

**File:** `/home/don/dcli/src/config/mod.rs`

**Changes:**
1. Extend `ModuleManifest` struct with new optional fields:
```rust
#[derive(Debug, Deserialize, Clone)]
pub struct ModuleManifest {
    pub description: String,
    pub conflicts: Vec<String>,
    pub post_install_hook: Option<String>,
    pub hook_behavior: String,
    pub package_files: Vec<String>,
    
    // NEW FIELDS (optional for backward compatibility)
    pub author: Option<String>,
    pub version: Option<String>,
    pub tags: Option<Vec<String>>,
    pub license: Option<String>,
    pub upstream_url: Option<String>,
}
```

2. Add validation function:
```rust
pub fn validate_module_for_sharing(module: &ModuleStructure) -> Result<()> {
    let manifest = module.get_manifest();
    
    // Check required fields
    if manifest.description.trim().is_empty() {
        anyhow::bail!("Module must have a non-empty description");
    }
    
    if manifest.author.is_none() || manifest.author.as_ref().unwrap().trim().is_empty() {
        anyhow::bail!("Module must have an 'author' field (your GitHub/GitLab username)");
    }
    
    if manifest.version.is_none() || manifest.version.as_ref().unwrap().trim().is_empty() {
        anyhow::bail!("Module must have a 'version' field (e.g., '1.0.0')");
    }
    
    // Validate semver format (basic check)
    if let Some(ver) = &manifest.version {
        if !ver.chars().any(|c| c.is_numeric()) {
            anyhow::bail!("Version must follow semantic versioning (e.g., '1.0.0')");
        }
    }
    
    Ok(())
}
```

3. Add to `Config` struct:
```rust
pub struct Config {
    // ... existing fields
    pub modules_repo_url: Option<String>,
}
```

Default in config loading: `https://github.com/theblackdon/dcli-modules.git`

### Phase 2: Download Command Implementation

**File:** `/home/don/dcli/src/commands/module.rs`

**New functions:**

```rust
/// Download module(s) from community repository
pub fn download(paths: &ConfigPaths, module_name: Option<String>) -> Result<()> {
    if module_name.is_none() {
        download_interactive(paths)
    } else {
        download_specific(paths, &module_name.unwrap())
    }
}

/// Interactive module download with fzf
pub fn download_interactive(paths: &ConfigPaths) -> Result<()> {
    // 1. Show disclaimer (first time or always)
    show_download_disclaimer()?;
    
    // 2. Clone/update repository
    let repo_path = clone_or_update_modules_repo(paths)?;
    
    // 3. List available modules
    let remote_modules = list_remote_modules(&repo_path)?;
    
    if remote_modules.is_empty() {
        println!("{}", "No modules found in repository".yellow());
        return Ok(());
    }
    
    // 4. Display with fzf
    let selected = select_modules_with_fzf(&remote_modules, &repo_path)?;
    
    if selected.is_empty() {
        println!("{}", "No modules selected".yellow());
        return Ok(());
    }
    
    // 5. Download selected modules
    for module_name in &selected {
        download_module(module_name, &repo_path, paths)?;
    }
    
    // 6. Ask to enable
    if prompt_yes_no("Enable downloaded modules now?")? {
        for module_name in &selected {
            // Enable each module
            enable(paths, Some(module_name.clone()), false)?;
        }
    }
    
    println!();
    println!("{}", "✓ Modules downloaded successfully!".green());
    println!("Run {} to install packages", "dcli sync".cyan());
    
    Ok(())
}

/// Clone or update the community modules repository
fn clone_or_update_modules_repo(paths: &ConfigPaths) -> Result<PathBuf> {
    let cache_dir = dirs::cache_dir()
        .ok_or_else(|| anyhow::anyhow!("Could not determine cache directory"))?
        .join("dcli");
    
    fs::create_dir_all(&cache_dir)?;
    
    let repo_path = cache_dir.join("modules-repo");
    let config = crate::config::load_config(paths)?;
    let repo_url = config.modules_repo_url
        .unwrap_or_else(|| "https://github.com/theblackdon/dcli-modules.git".to_string());
    
    if repo_path.exists() {
        // Update existing repo
        println!("{} Updating module repository...", "→".blue());
        
        let output = Command::new("git")
            .args(["pull"])
            .current_dir(&repo_path)
            .output()?;
        
        if !output.status.success() {
            eprintln!("{} {}", "Warning:".yellow(), 
                     "Failed to update repository, using cached version");
        } else {
            println!("  {} Repository updated", "✓".green());
        }
    } else {
        // Clone repo
        println!("{} Cloning module repository...", "→".blue());
        
        let output = Command::new("git")
            .args(["clone", &repo_url, repo_path.to_str().unwrap()])
            .output()?;
        
        if !output.status.success() {
            anyhow::bail!("Failed to clone repository: {}", 
                         String::from_utf8_lossy(&output.stderr));
        }
        
        println!("  {} Repository cloned", "✓".green());
    }
    
    Ok(repo_path)
}

/// List all modules in the repository
fn list_remote_modules(repo_path: &Path) -> Result<Vec<RemoteModuleInfo>> {
    let modules_dir = repo_path.join("modules");
    
    if !modules_dir.exists() {
        return Ok(Vec::new());
    }
    
    let manager = crate::module::ModuleManager::new(/* adapted for remote path */);
    // Scan modules directory similar to existing list_modules logic
    // Return Vec<RemoteModuleInfo>
    
    Ok(modules)
}

/// Display modules with fzf and return selected
fn select_modules_with_fzf(modules: &[RemoteModuleInfo], repo_path: &Path) -> Result<Vec<String>> {
    // Similar to existing enable_interactive pattern
    // Format: "name | description | by @author | v1.0.0 | tags: x, y, z"
}

/// Copy module from repo to local modules directory
fn download_module(module_name: &str, repo_path: &Path, paths: &ConfigPaths) -> Result<()> {
    let src = repo_path.join("modules").join(module_name);
    let dest = paths.modules_dir().join(module_name);
    
    if dest.exists() {
        print!("Module {} already exists. Overwrite? [y/N] ", module_name.cyan());
        io::stdout().flush()?;
        let mut input = String::new();
        io::stdin().read_line(&mut input)?;
        
        if !input.trim().eq_ignore_ascii_case("y") {
            println!("  {} Skipped {}", "→".yellow(), module_name);
            return Ok(());
        }
        
        fs::remove_dir_all(&dest)?;
    }
    
    println!("{} Downloading {}...", "→".blue(), module_name.cyan());
    
    // Create parent directories
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    
    // Copy directory recursively
    copy_dir_all(&src, &dest)?;
    
    println!("  {} Downloaded to {}", "✓".green(), dest.display());
    
    Ok(())
}

/// Show disclaimer about community modules
fn show_download_disclaimer() -> Result<()> {
    println!();
    println!("{}", "⚠️  COMMUNITY MODULES DISCLAIMER".yellow().bold());
    println!("{}", "━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━".yellow());
    println!("These modules are community-contributed and NOT REVIEWED.");
    println!("Always inspect module contents before enabling.");
    println!("Use at your own risk.");
    println!();
    
    print!("Continue? [y/N] ");
    io::stdout().flush()?;
    
    let mut input = String::new();
    io::stdin().read_line(&mut input)?;
    
    if !input.trim().eq_ignore_ascii_case("y") {
        anyhow::bail!("Download cancelled");
    }
    
    Ok(())
}

struct RemoteModuleInfo {
    name: String,
    description: String,
    author: Option<String>,
    version: Option<String>,
    tags: Vec<String>,
}
```

### Phase 3: Upload Command Implementation

**File:** `/home/don/dcli/src/commands/module.rs`

**New functions:**

```rust
/// Upload module(s) to community repository
pub fn upload(paths: &ConfigPaths, module_name: Option<String>) -> Result<()> {
    if module_name.is_none() {
        upload_interactive(paths)
    } else {
        upload_specific(paths, &module_name.unwrap())
    }
}

/// Interactive module upload
pub fn upload_interactive(paths: &ConfigPaths) -> Result<()> {
    let manager = crate::module::ModuleManager::new(paths);
    let all_modules = manager.list_modules()?;
    
    if all_modules.is_empty() {
        println!("{}", "No modules found to upload".yellow());
        return Ok(());
    }
    
    // fzf selection
    let selected = select_modules_for_upload(&all_modules, paths)?;
    
    if selected.is_empty() {
        println!("{}", "No modules selected".yellow());
        return Ok(());
    }
    
    // Clone/update repo
    let repo_path = clone_or_update_modules_repo(paths)?;
    
    // Upload each module
    for module_name in &selected {
        upload_module(module_name, paths, &repo_path)?;
    }
    
    Ok(())
}

/// Upload a specific module
fn upload_module(module_name: &str, paths: &ConfigPaths, repo_path: &Path) -> Result<()> {
    println!();
    println!("{} Uploading module: {}", "→".blue(), module_name.cyan());
    
    // 1. Load and validate module
    let manager = crate::module::ModuleManager::new(paths);
    let module_path = manager.resolve_module_path(module_name)?;
    let module = crate::config::load_module(&paths.modules_dir().join(&module_path))?;
    
    println!("  {} Validating module...", "→".blue());
    crate::config::validate_module_for_sharing(&module)?;
    
    let manifest = module.get_manifest();
    println!("    ✓ Description: {}", manifest.description);
    println!("    ✓ Author: {}", manifest.author.as_ref().unwrap());
    println!("    ✓ Version: {}", manifest.version.as_ref().unwrap());
    
    if let Some(tags) = &manifest.tags {
        println!("    → Tags: {}", tags.join(", "));
    }
    
    // 2. Copy module to repo
    
    // 2. Check if module already exists (conflict detection)
    if dest.exists() {
        // Load existing module to check author
        let existing_module = crate::config::load_module(&dest)?;
        let existing_author = existing_module.get_manifest().author.as_ref();
        let current_author = manifest.author.as_ref().unwrap();
        
        if existing_author != Some(current_author) {
            // Different author - name conflict!
            eprintln!();
            eprintln!("{}", "✗ Module name conflict!".red().bold());
            eprintln!("A module named '{}' already exists by author: {}", 
                     module_name.yellow(), 
                     existing_author.unwrap_or(&"unknown".to_string()).cyan());
            eprintln!();
            eprintln!("Please choose a more unique name, such as:");
            eprintln!("  • {}/{}", current_author, module_name.split('/').last().unwrap());
            eprintln!("  • {}-{}", module_name, current_author);
            eprintln!("  • {}-custom", module_name);
            eprintln!();
            anyhow::bail!("Module name already taken");
        }
        
        // Same author - allow update
        print!("  Module already exists (your module). Update to v{}? [y/N] ", 
               manifest.version.as_ref().unwrap());
        io::stdout().flush()?;
        let mut input = String::new();
        io::stdin().read_line(&mut input)?;
        
        if !input.trim().eq_ignore_ascii_case("y") {
            println!("  {} Upload cancelled", "→".yellow());
            return Ok(());
        }
        
        fs::remove_dir_all(&dest)?;
    }
        fs::remove_dir_all(&dest)?;
    }
    
    println!("  {} Copying to repository...", "→".blue());
    
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    
    copy_dir_all(&src, &dest)?;
    println!("    ✓ Copied");
    
    // 3. Git operations
    println!("  {} Committing changes...", "→".blue());
    
    let author = manifest.author.as_ref().unwrap();
    let version = manifest.version.as_ref().unwrap();
    let commit_msg = format!("Add module: {} v{} by @{}", module_name, version, author);
    
    // git add
    Command::new("git")
        .args(["add", "modules"])
        .current_dir(repo_path)
        .status()?;
    
    // git commit
    let commit_output = Command::new("git")
        .args(["commit", "-m", &commit_msg])
        .current_dir(repo_path)
        .output()?;
    
    if !commit_output.status.success() {
        let stderr = String::from_utf8_lossy(&commit_output.stderr);
        if stderr.contains("nothing to commit") {
            println!("    → No changes to commit (module unchanged)");
        } else {
            eprintln!("    {} Commit failed: {}", "✗".red(), stderr);
            anyhow::bail!("Failed to commit changes");
        }
    } else {
        println!("    ✓ Committed");
    }
    
    // 4. git push
    println!("  {} Pushing to remote...", "→".blue());
    
    let push_output = Command::new("git")
        .args(["push"])
        .current_dir(repo_path)
        .output()?;
    
    if !push_output.status.success() {
        let stderr = String::from_utf8_lossy(&push_output.stderr);
        eprintln!("    {} Push failed: {}", "✗".red(), stderr);
        println!();
        println!("Make sure you have:");
        println!("  1. Write access to the repository");
        println!("  2. Git credentials configured (SSH key or token)");
        println!("  3. Run: git config --global user.name 'Your Name'");
        println!("  4. Run: git config --global user.email 'you@example.com'");
        anyhow::bail!("Failed to push to remote");
    }
    
    println!("    ✓ Pushed successfully");
    println!();
    println!("{} Module uploaded!", "✓".green());
    println!("  View at: https://github.com/theblackdon/dcli-modules/tree/main/modules/{}", module_name);
    
    Ok(())
}

/// Helper to copy directory recursively
fn copy_dir_all(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)?;
    
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        
        if ty.is_dir() {
            copy_dir_all(&entry.path(), &dst.join(entry.file_name()))?;
        } else {
            fs::copy(entry.path(), dst.join(entry.file_name()))?;
        }
    }
    
    Ok(())
}
```

### Phase 4: CLI Integration

**File:** `/home/don/dcli/src/main.rs`

**Changes:**

1. Add to `ModuleAction` enum:
```rust
#[derive(Subcommand)]
pub enum ModuleAction {
    /// List available modules
    List {
        #[arg(long)]
        json: bool,
    },
    
    /// Enable module(s)
    Enable {
        module: Option<String>,
        #[arg(long)]
        json: bool,
    },
    
    /// Disable module(s)
    Disable {
        module: Option<String>,
        #[arg(long)]
        json: bool,
    },
    
    /// Run post-install hook
    RunHook {
        module: Option<String>,
    },
    
    /// Upload module(s) to community repository
    Upload {
        module: Option<String>,
    },
    
    /// Download module(s) from community repository
    Download {
        module: Option<String>,
    },
}
```

2. Wire in main command match:
```rust
Commands::Module { action } => match action {
    ModuleAction::List { json } => module::list(&paths, *json),
    ModuleAction::Enable { module, json } => {
        if module.is_none() {
            module::enable_interactive(&paths, *json)
        } else {
            module::enable(&paths, module.clone(), *json)
        }
    }
    ModuleAction::Disable { module, json } => {
        if module.is_none() {
            module::disable_interactive(&paths, *json)
        } else {
            module::disable(&paths, module.clone(), *json)
        }
    }
    ModuleAction::RunHook { module } => {
        if module.is_none() {
            module::run_hook_interactive(&paths)
        } else {
            module::run_hook(&paths, module.as_ref().unwrap())
        }
    }
    ModuleAction::Upload { module } => {
        module::upload(&paths, module.clone())
    }
    ModuleAction::Download { module } => {
        module::download(&paths, module.clone())
    }
}
```

### Phase 5: External Repository Setup

**Create GitHub repository:** `theblackdon/dcli-modules`

**Initial files:**

1. **README.md**:
```markdown
# dcli Community Modules

Community-contributed package modules for dcli (Arch Linux declarative package manager).

## Disclaimer

⚠️ **These modules are community-contributed and NOT REVIEWED.**
Always inspect module contents before using. Use at your own risk.

## Categories

- `window-managers/` - Tiling and floating window managers
- `desktop-environments/` - Full desktop environments
- `development/` - Development tools and language stacks
- `gaming/` - Gaming platforms and tools
- `media/` - Media players, editors, streaming
- `productivity/` - Office suites, note-taking, etc.
- `system/` - System utilities and tools
- `networking/` - Network tools and services
- `tools/` - General utilities
- `packages/` - Misc package collections
- `other/` - Uncategorized modules

## Usage

### Download Modules
```bash
dcli module download              # Interactive selection
dcli module download gaming/steam # Download specific module
```

### Upload Modules
```bash
dcli module upload                    # Interactive selection
dcli module upload window-managers/i3 # Upload specific module
```

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for module creation guidelines.

### Quick Start

1. Create your module in `~/.config/arch-config/modules/`
2. Add required metadata to `module.yaml`:
   - `author`: Your GitHub username
   - `version`: Semantic version (e.g., "1.0.0")
   - `description`: Clear description
3. Run `dcli module upload`
4. Authenticate with git (SSH key or HTTPS token)

## License

Individual modules may have different licenses. Check each module's `license` field.
```

2. **CONTRIBUTING.md**:
```markdown
# Contributing Modules

Thank you for contributing to the dcli community!

## Module Requirements

### Required Fields
- `description`: Clear, concise description
- `author`: Your GitHub/GitLab username
- `version`: Semantic versioning (e.g., "1.0.0")

### Optional Fields
- `tags`: Array of searchable tags
- `license`: License identifier (MIT, GPL-3.0, etc.)
- `upstream_url`: Link to project documentation
- `conflicts`: List of conflicting modules

## Module Structure

### Directory Format (Recommended)
```
modules/category/module-name/
├── module.yaml       # Manifest with metadata
├── packages.yaml     # Package list
└── scripts/          # Optional post-install scripts
    └── setup.sh
```

### Legacy Format
```
modules/category/module-name.yaml
```

## Categories

Choose the most appropriate category:
- window-managers
- desktop-environments
- development
- gaming
- media
- productivity
- system
- networking
- tools
- packages
- other

## Upload Process

1. Create module locally
2. Test with `dcli module enable <name>` and `dcli sync`
3. Upload with `dcli module upload`
4. Module appears immediately (no review process)

## Best Practices

- Test your module before uploading
- Use clear, descriptive names
- Add useful tags for discoverability
- Include post-install hooks if needed
- Document any conflicts
- Keep packages organized

## Code of Conduct

- Be respectful and helpful
- Don't upload malicious code
- Respect package licenses
- Keep modules focused and useful
```

3. **Directory structure**:
```
dcli-modules/
├── README.md
├── CONTRIBUTING.md
├── LICENSE (MIT or your choice)
├── .gitignore
└── modules/
    ├── window-managers/.gitkeep
    ├── desktop-environments/.gitkeep
    ├── development/.gitkeep
    ├── gaming/.gitkeep
    ├── media/.gitkeep
    ├── productivity/.gitkeep
    ├── system/.gitkeep
    ├── networking/.gitkeep
    ├── tools/.gitkeep
    ├── packages/.gitkeep
    └── other/.gitkeep
```

## Testing Plan

1. **Unit tests** (if applicable):
   - Module validation logic
   - Metadata parsing

2. **Manual testing**:
   - Upload a test module
   - Download the same module
   - Verify file integrity
   - Test with categories
   - Test error cases (missing fields, network errors)

3. **Integration testing**:
   - Full workflow: create → upload → download → enable → sync

## Error Handling

### Common Errors to Handle

1. **Git not installed**
   ```
   Error: git command not found
   Please install git: sudo pacman -S git
   ```

2. **No network connection**
   ```
   Error: Failed to clone/update repository
   Check your internet connection
   ```

3. **Authentication failure**
   ```
   Error: Push failed - authentication required
   
   To upload modules, you need git credentials:
   - Set up SSH key: https://docs.github.com/en/authentication
   - Or use HTTPS with token
   ```

4. **Missing required fields**
   ```
   Error: Module validation failed
   Required fields missing:
     ✗ author: GitHub/GitLab username required
     ✗ version: Semantic version required (e.g., "1.0.0")
   ```

5. **Module already exists (download)**
   ```
   Module 'gaming/steam' already exists
   Overwrite? [y/N]
   ```

## Files Modified Summary

1. `/home/don/dcli/src/config/mod.rs`
   - Add fields to `ModuleManifest`: author, version, tags, license, upstream_url
   - Add `modules_repo_url` to `Config`
   - Add `validate_module_for_sharing()` function

2. `/home/don/dcli/src/commands/module.rs`
   - Add `upload()`, `upload_interactive()`, `upload_module()`
   - Add `download()`, `download_interactive()`, `download_module()`
   - Add `clone_or_update_modules_repo()`
   - Add `list_remote_modules()`, `select_modules_with_fzf()`
   - Add `show_download_disclaimer()`, `copy_dir_all()`
   - Add `RemoteModuleInfo` struct

3. `/home/don/dcli/src/main.rs`
   - Add `Upload` and `Download` variants to `ModuleAction` enum
   - Wire commands in match statement

4. `/home/don/dcli/Cargo.toml` (possibly)
   - Add `dirs` crate for cache directory (may already be present)

5. External: GitHub repository
   - Create `theblackdon/dcli-modules`
   - Add README.md, CONTRIBUTING.md, LICENSE
   - Set up directory structure

## Implementation Order

1. ✅ Phase 1: Metadata enhancement (config/mod.rs)
2. ✅ Phase 2: Download command (easier, no auth)
3. ✅ Phase 3: Upload command
4. ✅ Phase 4: CLI integration
5. ✅ Phase 5: Repository setup on GitHub
6. ✅ Testing and polish

## Estimated Effort

- **Phase 1**: 1-2 hours (struct extension, validation)
- **Phase 2**: 3-4 hours (download logic, fzf integration)
- **Phase 3**: 3-4 hours (upload logic, git operations)
- **Phase 4**: 1 hour (CLI wiring)
- **Phase 5**: 1 hour (repo setup, documentation)
- **Testing**: 1-2 hours

**Total: 10-14 hours** of focused development

## Security Considerations

- Modules are NOT sandboxed or reviewed
- Users must inspect before use
- Post-install hooks run with user permissions
- Git credentials required for upload
- Consider adding `.dclimoduleignore` in future for sensitive files

## Future Enhancements

- Module search by tags: `dcli module search <tag>`
- Module info before download: `dcli module info <name>`
- Version pinning: `dcli module download foo@1.2.0`
- Module ratings/downloads tracking
- Automated testing/validation in CI
- Contributor verification
