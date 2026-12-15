use std::fs;
use std::os::unix::fs as unix_fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use tempfile::TempDir;

struct Fixture {
    dir: TempDir,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
        let fixture = Self { dir };
        fs::create_dir_all(fixture.config().join("modules/testmod/files")).expect("module dir");
        fs::create_dir_all(fixture.home().join(".config")).expect("home config dir");
        fs::write(
            fixture.config().join("config.yaml"),
            "host: testhost\nenabled_modules:\n  - testmod\n",
        )
        .expect("config.yaml");
        fixture.set_dotfiles("");
        fixture
    }

    fn root(&self) -> &Path {
        self.dir.path()
    }

    fn home(&self) -> PathBuf {
        self.root().join("home")
    }

    fn config(&self) -> PathBuf {
        self.root().join("config")
    }

    fn source(&self, relative: &str) -> PathBuf {
        self.config().join("modules/testmod").join(relative)
    }

    fn target(&self, relative: &str) -> PathBuf {
        self.home().join(".config").join(relative)
    }

    fn set_dotfiles(&self, body: &str) {
        let manifest = if body.trim().is_empty() {
            "description: test module\ndotfiles: []\n".to_string()
        } else {
            format!("description: test module\ndotfiles:\n{}", body)
        };
        fs::write(self.config().join("modules/testmod/module.yaml"), manifest)
            .expect("module.yaml");
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_dcli"))
            .args(args)
            .env("HOME", self.home())
            .env("DCLI_CONFIG_DIR", self.config())
            .env_remove("ARCH_CONFIG_DIR")
            .output()
            .expect("run dcli")
    }

    fn json(&self, args: &[&str]) -> (Option<i32>, serde_json::Value) {
        let output = self.run(args);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let value = serde_json::from_str(&*stdout).unwrap_or_else(|err| {
            panic!(
                "expected JSON from {:?}: {}\nstdout:\n{}\nstderr:\n{}",
                args,
                err,
                stdout,
                String::from_utf8_lossy(&output.stderr)
            )
        });
        (output.status.code(), value)
    }

    fn plan(&self) -> serde_json::Value {
        let (_, value) = self.json(&["dotfiles", "apply", "--dry-run", "--json"]);
        value
    }

    fn action_of(&self, plan: &serde_json::Value) -> String {
        plan["actions"][0]["action"]
            .as_str()
            .unwrap_or_else(|| panic!("missing action in {}", plan))
            .to_string()
    }

    fn apply_ok(&self) -> serde_json::Value {
        let (code, value) = self.json(&["dotfiles", "apply", "--json"]);
        assert_eq!(code, Some(0), "apply failed: {}", value);
        value
    }

    fn state_file(&self) -> PathBuf {
        let hosts = self.config().join("state/hosts");
        let host = fs::read_dir(&hosts)
            .expect("hosts dir")
            .next()
            .expect("host entry")
            .expect("host path")
            .path();
        host.join("dotfiles-state.yaml")
    }
}

#[test]
fn file_target_is_linked() {
    let fixture = Fixture::new();
    fs::write(fixture.source("files/foo"), "hello\n").unwrap();
    fixture.set_dotfiles("  - source: files/foo\n    target: ~/.config/foo\n");

    let plan = fixture.plan();
    assert_eq!(fixture.action_of(&plan), "create");

    fixture.apply_ok();
    let target = fixture.target("foo");
    assert!(target.is_symlink(), "{} is not a symlink", target.display());
    assert_eq!(
        fs::canonicalize(&target).unwrap(),
        fs::canonicalize(fixture.source("files/foo")).unwrap()
    );
}

#[test]
fn directory_target_is_linked() {
    let fixture = Fixture::new();
    fs::create_dir_all(fixture.source("files/dir")).unwrap();
    fs::write(fixture.source("files/dir/app.conf"), "x\n").unwrap();
    fixture.set_dotfiles("  - source: files/dir\n    target: ~/.config/dir\n");

    let plan = fixture.plan();
    assert_eq!(fixture.action_of(&plan), "create");

    fixture.apply_ok();
    let target = fixture.target("dir");
    assert!(target.is_symlink(), "{} is not a symlink", target.display());
    assert_eq!(
        fs::canonicalize(&target).unwrap(),
        fs::canonicalize(fixture.source("files/dir")).unwrap()
    );
}

#[test]
fn dangling_link_under_modules_is_replaced() {
    let fixture = Fixture::new();
    fs::write(fixture.source("files/foo"), "hello\n").unwrap();
    fixture.set_dotfiles("  - source: files/foo\n    target: ~/.config/foo\n");

    let target = fixture.target("foo");
    unix_fs::symlink(fixture.source("files/gone"), &target).unwrap();

    let plan = fixture.plan();
    assert_eq!(fixture.action_of(&plan), "replace-link");

    fixture.apply_ok();
    assert!(target.is_symlink());
    assert_eq!(
        fs::canonicalize(&target).unwrap(),
        fs::canonicalize(fixture.source("files/foo")).unwrap()
    );
}

#[test]
fn foreign_link_is_a_conflict() {
    let fixture = Fixture::new();
    fs::write(fixture.source("files/foo"), "hello\n").unwrap();
    fixture.set_dotfiles("  - source: files/foo\n    target: ~/.config/foo\n");

    let elsewhere = fixture.root().join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    fs::write(elsewhere.join("foo"), "foreign\n").unwrap();
    let foreign = elsewhere.join("foo");
    let target = fixture.target("foo");
    unix_fs::symlink(&foreign, &target).unwrap();

    let plan = fixture.plan();
    assert_eq!(fixture.action_of(&plan), "conflict");

    let (code, _) = fixture.json(&["dotfiles", "apply", "--json"]);
    assert_eq!(code, Some(1));
    assert_eq!(fs::read_link(&target).unwrap(), foreign);
}

#[test]
fn target_nested_under_dir_link_is_rejected() {
    let fixture = Fixture::new();
    fs::create_dir_all(fixture.source("files/tree")).unwrap();
    fs::write(fixture.source("files/tree/inner"), "x\n").unwrap();
    fs::write(fixture.source("files/bar"), "y\n").unwrap();
    fixture.set_dotfiles(
        "  - source: files/tree\n    target: ~/.config/tree\n  - source: files/bar\n    target: ~/.config/tree/bar\n",
    );

    let (code, report) = fixture.json(&["dotfiles", "apply", "--dry-run", "--json"]);
    assert_eq!(code, Some(2), "{}", report);
    let errors = report["errors"].to_string();
    assert!(
        errors.contains("Overlapping targets"),
        "unexpected errors: {}",
        errors
    );
}

#[test]
fn parent_child_target_overlap_is_rejected() {
    let fixture = Fixture::new();
    fs::write(fixture.source("files/foo"), "x\n").unwrap();
    fs::write(fixture.source("files/bar"), "y\n").unwrap();
    fixture.set_dotfiles(
        "  - source: files/foo\n    target: ~/.config/foo\n  - source: files/bar\n    target: ~/.config/foo/bar\n",
    );

    let (code, report) = fixture.json(&["dotfiles", "apply", "--dry-run", "--json"]);
    assert_eq!(code, Some(2), "{}", report);
    let errors = report["errors"].to_string();
    assert!(
        errors.contains("Overlapping targets"),
        "unexpected errors: {}",
        errors
    );
}

#[test]
fn missing_source_is_reported() {
    let fixture = Fixture::new();
    fixture.set_dotfiles("  - source: files/missing\n    target: ~/.config/missing\n");

    let (code, report) = fixture.json(&["dotfiles", "apply", "--dry-run", "--json"]);
    assert_eq!(code, Some(2), "{}", report);
    let errors = report["errors"].to_string();
    assert!(errors.contains("testmod"), "{}", errors);
    assert!(errors.contains("files/missing"), "{}", errors);
    assert!(errors.contains(".config/missing"), "{}", errors);
}

#[test]
fn symlinked_config_dir_is_resolved() {
    let fixture = Fixture::new();
    let config_dir = fixture.home().join(".config");
    let real_config = fixture.home().join("real-config");
    fs::create_dir_all(&real_config).unwrap();
    fs::remove_dir(&config_dir).unwrap();
    unix_fs::symlink(&real_config, &config_dir).unwrap();

    fs::write(fixture.source("files/foo"), "hello\n").unwrap();
    fixture.set_dotfiles("  - source: files/foo\n    target: ~/.config/foo\n");

    let plan = fixture.plan();
    let planned_target = plan["actions"][0]["target"].as_str().unwrap();
    assert!(
        planned_target.ends_with("real-config/foo"),
        "unexpected target: {}",
        planned_target
    );

    fixture.apply_ok();
    assert!(real_config.join("foo").is_symlink());
}

#[test]
fn real_file_is_backed_up_then_linked() {
    let fixture = Fixture::new();
    fs::write(fixture.source("files/foo"), "new\n").unwrap();
    fixture.set_dotfiles("  - source: files/foo\n    target: ~/.config/foo\n");

    let target = fixture.target("foo");
    fs::write(&target, "old\n").unwrap();

    let plan = fixture.plan();
    assert_eq!(fixture.action_of(&plan), "backup-then-link");

    fixture.apply_ok();
    assert!(target.is_symlink());

    let (code, status) = fixture.json(&["dotfiles", "status", "--json"]);
    assert_eq!(code, Some(0));
    let backups = status["backups"].as_array().unwrap();
    assert_eq!(backups.len(), 1, "{}", status);
    let stored = backups[0]["path"].as_str().unwrap();
    assert!(Path::new(stored).exists(), "backup missing: {}", stored);
    assert!(fixture.state_file().exists());
}

#[test]
fn copy_mode_refuses_local_changes() {
    let fixture = Fixture::new();
    fs::write(fixture.source("files/foo.conf"), "one\n").unwrap();
    fixture.set_dotfiles(
        "  - source: files/foo.conf\n    target: ~/.config/foo.conf\n    mode: copy\n",
    );

    fixture.apply_ok();
    let target = fixture.target("foo.conf");
    assert!(!target.is_symlink());
    assert_eq!(fs::read_to_string(&target).unwrap(), "one\n");

    fs::write(&target, "local edit\n").unwrap();
    let (code, report) = fixture.json(&["dotfiles", "apply", "--json"]);
    assert_eq!(code, Some(1), "{}", report);
    assert_eq!(fs::read_to_string(&target).unwrap(), "local edit\n");
}
