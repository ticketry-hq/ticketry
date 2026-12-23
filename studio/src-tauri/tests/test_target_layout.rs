//! Every file in `tests/` runs, in exactly one test target.
//!
//! `autotests` is off so the cross-slice tests can share one binary, which
//! means Cargo no longer notices a new file by itself. This contract does, and
//! it keeps tests that need their own process out of the shared one.
//!
//! Workspace crates follow the same rule in Cargo's own layout: tests live in
//! `tests/it/`, one binary per crate, and only a test that needs its own
//! process is a file directly in `tests/`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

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

/// Crates whose test files stay separate for another reason: scripts and docs
/// select the chat host's live and pinned-runtime tests by target name.
const SEPARATE_CRATE_TARGETS: &[&str] = &["ticketry-chat-host"];

/// The one file per shared crate binary that may install its process logger.
const SHARED_CRATE_LOGGERS: &[&str] = &["ticketry-agent-execution/launch_delivery"];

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

/// Every workspace crate's `tests/` directory.
fn crate_test_directories() -> Vec<(String, PathBuf)> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("crates");
    let mut directories = Vec::new();
    for tier in fs::read_dir(crates).expect("read crates/") {
        let Ok(tier) = fs::read_dir(tier.expect("read crates/ entry").path()) else {
            continue;
        };
        for package in tier {
            let package = package.expect("read crate tier entry");
            let tests = package.path().join("tests");
            if tests.is_dir() {
                let name = package.file_name().into_string().expect("UTF-8 crate name");
                directories.push((name, tests));
            }
        }
    }
    assert!(!directories.is_empty(), "no crate tests found");
    directories
}

/// The `.rs` files directly in `directory`, by stem.
fn rust_files(directory: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };
    entries
        .map(|entry| entry.expect("read test directory entry").file_name())
        .filter_map(|name| Some(name.to_str()?.strip_suffix(".rs")?.to_owned()))
        .collect()
}

#[test]
fn crate_tests_share_one_binary_per_crate() {
    let needs_own_process = |file: &str, source: &str| {
        NEEDS_OWN_PROCESS.iter().copied().find(|text| {
            let own_logger =
                *text == "configure_process_file_log(" && SHARED_CRATE_LOGGERS.contains(&file);
            source.contains(text) && !own_logger
        })
    };
    for (package, tests) in crate_test_directories() {
        let separate = rust_files(&tests);
        let shared = tests.join("it");
        let has_shared = shared.join("main.rs").is_file();
        if (has_shared || separate.len() > 1) && !SEPARATE_CRATE_TARGETS.contains(&package.as_str())
        {
            for name in &separate {
                assert!(
                    needs_own_process(name, &sources(&tests, name)).is_some(),
                    "{package}: move tests/{name}.rs into tests/it/ and list it in \
                     tests/it/main.rs; it links another binary for no reason"
                );
            }
        }
        if !has_shared {
            continue;
        }

        let files = rust_files(&shared);
        let all: String = files
            .iter()
            .map(|name| read(&shared.join(format!("{name}.rs"))))
            .collect();
        for name in files.iter().filter(|name| *name != "main") {
            assert!(
                all.contains(&format!("mod {name};"))
                    || all.contains(&format!("#[path = \"{name}.rs\"]")),
                "{package}: tests/it/{name}.rs never runs; list it in tests/it/main.rs"
            );
            let source = sources(&shared, name);
            if let Some(text) = needs_own_process(&format!("{package}/{name}"), &source) {
                panic!(
                    "{package}: tests/it/{name}.rs uses `{text}`; move it to tests/{name}.rs \
                     so it gets its own process"
                );
            }
            // `--exact` with a bare name matches no test here, and that passes.
            assert!(
                !source.contains("current_exe()") || source.contains(&format!("\"{name}::")),
                "{package}: tests/it/{name}.rs reruns itself; name the test \"{name}::<test>\""
            );
        }
    }
}
