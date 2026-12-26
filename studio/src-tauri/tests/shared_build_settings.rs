//! Every build and test command reuses one set of third-party builds.
//!
//! Cargo keeps a separate copy of a crate for each feature set it is asked
//! for, plus a copy of everything above it. A test-only feature on a crate the
//! application ships therefore rebuilds much of the application.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

const TARGET: &str = "aarch64-apple-darwin";

/// Crates whose tests may ask for more of a dependency.
const ALLOWED: &[(&str, &str)] = &[
    // The mock window runtime behind the transport and desktop command tests.
    ("tauri-graphql", "tauri"),
    ("ticketry-desktop", "tauri"),
    ("ticketry-desktop", "tauri-runtime-wry"),
];

type Features = BTreeMap<String, BTreeSet<String>>;

/// Third-party packages a command compiles, with each feature set it asks for.
fn features(package: &str, edges: &str) -> Features {
    let output = Command::new(env!("CARGO"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        // CI sets CARGO_TERM_COLOR=always, which would colour the ` (*)` below.
        .args(["tree", "--locked", "--offline", "--color", "never"])
        .args(["--target", TARGET])
        .args(["--package", package, "--edges", edges])
        .args(["--prefix", "none", "--format", "{p}|{f}"])
        .output()
        .expect("run cargo tree");
    assert!(
        output.status.success(),
        "cargo tree -p {package}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let mut found = Features::new();
    for line in String::from_utf8(output.stdout).unwrap().lines() {
        let Some((package, features)) = line.trim_end_matches(" (*)").split_once('|') else {
            continue;
        };
        // Workspace crates print their folder.
        if !package.contains("(/") {
            found
                .entry(package.trim_end_matches(" (proc-macro)").to_owned())
                .or_default()
                .insert(features.to_owned());
        }
    }
    found
}

fn workspace_crates() -> Vec<String> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("crates");
    let mut names: Vec<String> = std::fs::read_dir(crates)
        .expect("read crates/")
        .filter_map(|tier| std::fs::read_dir(tier.unwrap().path()).ok())
        .flatten()
        .map(|entry| entry.unwrap())
        .filter(|entry| entry.path().join("Cargo.toml").is_file())
        .map(|entry| entry.file_name().into_string().unwrap())
        // Built on its own, before the application.
        .filter(|name| name != "ticketry-hook")
        .collect();
    names.sort();
    names
}

#[test]
fn tests_reuse_the_applications_third_party_builds() {
    let application = features("ticketry", "normal,build");
    assert!(application.len() > 100, "cargo tree listed too little");
    let mut packages = workspace_crates();
    packages.push("ticketry".to_owned());

    let mut splits = Vec::new();
    for package in &packages {
        for (dependency, asked) in features(package, "normal,build,dev") {
            let Some(shipped) = application.get(&dependency) else {
                continue; // Only tests use it, so there is no copy to share.
            };
            let name = dependency.split(' ').next().unwrap();
            if ALLOWED.contains(&(package.as_str(), name)) {
                continue;
            }
            for extra in asked.difference(shipped) {
                splits.push(format!("{package}: {dependency} [{extra}]"));
            }
        }
    }
    assert!(
        splits.is_empty(),
        "these tests would build a second copy of a crate the application already builds; \
         drop the extra feature, or run `bun run features:sync`:\n{}",
        splits.join("\n")
    );
}

/// The build script behind this catches the environment; this catches files.
#[test]
fn no_cargo_configuration_overrides_the_build_settings() {
    let mut directory = Path::new(env!("CARGO_MANIFEST_DIR"));
    let repository = directory.ancestors().nth(2).expect("repository root");
    loop {
        for name in [".cargo/config.toml", ".cargo/config"] {
            let file = directory.join(name);
            let source = std::fs::read_to_string(&file).unwrap_or_default();
            assert!(
                !["[profile", "rustflags", "incremental"]
                    .iter()
                    .any(|setting| source.contains(setting)),
                "{} overrides build settings; put them in studio/src-tauri/Cargo.toml",
                file.display()
            );
        }
        if directory == repository {
            break;
        }
        directory = directory.parent().expect("inside the repository");
    }
}
