//! Every file in `tests/` runs, in exactly one test target.
//!
//! `autotests` is off so the cross-slice tests can share one binary, which
//! means Cargo no longer notices a new file by itself. This contract does, and
//! it keeps tests that need their own process out of the shared one.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// Source text that changes process-wide state, or a fixture that does.
const NEEDS_OWN_PROCESS: &[&str] = &[
    "set_var(",
    "remove_var(",
    "set_current_dir(",
    "set_logger(",
    "configure_process_file_log(",
    "isolated_tmux",
    "IsolatedTmux",
    "TmuxEnvironmentOverride",
    "TerminalLifecycleHarness",
    "ExecutionHarness",
    "PlacementEnvironment",
    "worktree_completion_git",
];

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

/// The file names quoted after `prefix`, one per line of `source`.
fn listed(source: &str, prefix: &str) -> Vec<String> {
    source
        .lines()
        .filter_map(|line| line.trim().strip_prefix(prefix))
        .filter_map(|rest| rest.split_once(".rs\"").map(|(name, _)| name.to_owned()))
        .collect()
}

/// `tests/<name>.rs` and everything below `tests/<name>/`.
fn sources(tests: &Path, name: &str) -> String {
    let mut source = read(&tests.join(format!("{name}.rs")));
    let mut pending = vec![tests.join(name)];
    while let Some(directory) = pending.pop() {
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries {
            let path = entry.expect("read test directory entry").path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                source.push_str(&read(&path));
            }
        }
    }
    source
}

/// The files a shared binary lists, without the fixtures beside them.
fn shared_files(target: &str) -> Vec<String> {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut files = listed(&read(&tests.join(target).join("main.rs")), "#[path = \"../");
    files.retain(|name| !name.contains('/'));
    files
}

#[test]
fn every_test_file_belongs_to_exactly_one_target() {
    let package = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut owners: BTreeMap<String, usize> = BTreeMap::new();
    for entry in fs::read_dir(package.join("tests")).expect("read tests/") {
        let entry = entry.expect("read tests/ entry");
        let name = entry.file_name();
        let name = name.to_str().expect("UTF-8 test file name");
        if let Some(stem) = name.strip_suffix(".rs") {
            owners.insert(stem.to_owned(), 0);
        } else if entry.path().join("main.rs").is_file() {
            owners.insert(format!("{name}/main"), 0);
        }
    }

    let targets = listed(&read(&package.join("Cargo.toml")), "path = \"tests/");
    let shared = [shared_files("it"), shared_files("terminal")].concat();
    for name in targets.iter().chain(&shared) {
        *owners
            .get_mut(name)
            .unwrap_or_else(|| panic!("tests/{name}.rs is listed but does not exist")) += 1;
    }

    let misplaced: Vec<_> = owners.iter().filter(|(_, count)| **count != 1).collect();
    assert!(
        misplaced.is_empty(),
        "list each file once, in a shared main.rs or as a [[test]] in Cargo.toml: {misplaced:?}"
    );
}

#[test]
fn shared_tests_leave_process_state_alone() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    for name in shared_files("it") {
        // This file names the forbidden text without using it.
        if name == "test_target_layout" {
            continue;
        }
        let source = sources(&tests, &name);
        for text in NEEDS_OWN_PROCESS {
            assert!(
                !source.contains(text),
                "tests/{name}.rs uses `{text}`: list it in tests/terminal/main.rs if it holds \
                 TMUX_ENV_LOCK, or make it a [[test]] in Cargo.toml"
            );
        }
    }
}

/// Two copies of `common` would mean two locks guarding one environment.
#[test]
fn terminal_tests_share_one_environment_lock() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    for name in shared_files("terminal") {
        let source = sources(&tests, &name);
        let second_copy = source.lines().map(str::trim).find(|line| {
            line.ends_with("mod common;")
                || line.starts_with("#[path = \"common/")
                || line.starts_with("#[path = \"../common/")
        });
        assert_eq!(
            second_copy, None,
            "tests/{name}.rs must `use crate::common` instead of compiling its own copy"
        );
    }
}
