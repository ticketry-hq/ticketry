use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

const TIERS: [(&str, u8); 6] = [
    ("foundation", 0),
    ("config", 1),
    ("worktracking", 2),
    ("execution", 3),
    ("surfaces", 4),
    ("app", 5),
];

const EXPECTED_CRATES: [&str; 29] = [
    "tauri-graphql",
    "ticketry-agent-execution",
    "ticketry-board-link",
    "ticketry-board-sync",
    "ticketry-chat-host",
    "ticketry-codex-app-server",
    "ticketry-data-directory",
    "ticketry-desktop",
    "ticketry-dev-tools",
    "ticketry-diagnostics",
    "ticketry-documents",
    "ticketry-edition",
    "ticketry-entities",
    "ticketry-graphql-schema",
    "ticketry-hook",
    "ticketry-installation",
    "ticketry-launch",
    "ticketry-mcp",
    "ticketry-phone",
    "ticketry-phone-link",
    "ticketry-planner",
    "ticketry-provider",
    "ticketry-runs",
    "ticketry-settings",
    "ticketry-shared-features",
    "ticketry-terminal",
    "ticketry-tool-discovery",
    "ticketry-work-management",
    "ticketry-workspace-runtime",
];

const SHARED_FEATURES: &str = "ticketry-shared-features";

#[derive(Debug)]
struct WorkspaceCrate {
    manifest: PathBuf,
    tier: String,
    rank: u8,
    dependencies: BTreeSet<String>,
}

fn package_name(manifest: &Path, source: &str) -> String {
    let mut in_package = false;
    for line in source.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_package = line == "[package]";
            continue;
        }
        if in_package {
            if let Some(name) = line
                .strip_prefix("name = \"")
                .and_then(|name| name.strip_suffix('"'))
            {
                return name.to_owned();
            }
        }
    }
    panic!("{} has no [package] name", manifest.display());
}

fn dependency_names(source: &str) -> BTreeSet<String> {
    let mut dependencies = BTreeSet::new();
    let mut in_dependencies = false;
    for line in source.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_dependencies = matches!(line, "[dependencies]" | "[dev-dependencies]");
            continue;
        }
        if !in_dependencies || line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((name, _)) = line.split_once('=') {
            dependencies.insert(name.trim().trim_matches('"').to_owned());
        }
    }
    dependencies
}

fn workspace_crates() -> BTreeMap<String, WorkspaceCrate> {
    let crates_directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("crates");
    let ranks: BTreeMap<&str, u8> = TIERS.into_iter().collect();
    let mut crates = BTreeMap::new();

    for tier_entry in fs::read_dir(&crates_directory)
        .unwrap_or_else(|error| panic!("read {}: {error}", crates_directory.display()))
    {
        let tier_path = tier_entry.expect("read tier entry").path();
        if !tier_path.is_dir() || !contains_crate_manifest(&tier_path) {
            continue;
        }
        let tier = tier_path
            .file_name()
            .and_then(|name| name.to_str())
            .expect("tier directory has a UTF-8 name");
        let rank = *ranks
            .get(tier)
            .unwrap_or_else(|| panic!("unknown crate tier: {tier}"));

        for crate_entry in fs::read_dir(&tier_path)
            .unwrap_or_else(|error| panic!("read {}: {error}", tier_path.display()))
        {
            let crate_path = crate_entry.expect("read crate entry").path();
            if !crate_path.is_dir() {
                continue;
            }
            let manifest = crate_path.join("Cargo.toml");
            assert!(
                manifest.is_file(),
                "crate directory has no Cargo.toml: {}",
                crate_path.display()
            );
            let source = fs::read_to_string(&manifest)
                .unwrap_or_else(|error| panic!("read {}: {error}", manifest.display()));
            let name = package_name(&manifest, &source);
            let previous = crates.insert(
                name.clone(),
                WorkspaceCrate {
                    manifest,
                    tier: tier.to_owned(),
                    rank,
                    dependencies: dependency_names(&source),
                },
            );
            assert!(previous.is_none(), "duplicate workspace package: {name}");
        }
    }
    crates
}

fn contains_crate_manifest(tier_path: &Path) -> bool {
    fs::read_dir(tier_path)
        .unwrap_or_else(|error| panic!("read {}: {error}", tier_path.display()))
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .any(|path| path.is_dir() && path.join("Cargo.toml").is_file())
}

#[test]
fn workspace_crates_follow_the_tier_layout() {
    let crates = workspace_crates();
    let actual: BTreeSet<&str> = crates.keys().map(String::as_str).collect();
    let expected: BTreeSet<&str> = EXPECTED_CRATES.into_iter().collect();
    assert_eq!(actual, expected, "workspace crate set changed");

    let mut violations = Vec::new();
    for (name, workspace_crate) in &crates {
        for dependency in &workspace_crate.dependencies {
            let Some(dependency_crate) = crates.get(dependency) else {
                continue;
            };
            if dependency_crate.rank > workspace_crate.rank {
                violations.push(format!(
                    "{name} ({}) depends upward on {dependency} ({}) in {}",
                    workspace_crate.tier,
                    dependency_crate.tier,
                    workspace_crate.manifest.display(),
                ));
            }
        }
    }

    assert!(
        violations.is_empty(),
        "crate tier dependencies must stay within a tier or point downward:\n{}",
        violations.join("\n")
    );
}

/// Cargo picks third-party features from the packages a command names, so a
/// crate outside the shared set builds its own copies of the dependencies.
#[test]
fn every_crate_but_the_hook_uses_the_shared_feature_set() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let root = fs::read_to_string(&root).expect("read the root manifest");
    let mut dependencies: BTreeMap<String, BTreeSet<String>> = workspace_crates()
        .into_iter()
        .map(|(name, workspace_crate)| (name, workspace_crate.dependencies))
        .collect();
    dependencies.insert("ticketry".to_owned(), dependency_names(&root));
    dependencies.remove(SHARED_FEATURES);

    let outside: Vec<&str> = dependencies
        .iter()
        .filter(|(_, names)| !names.contains(&format!("{SHARED_FEATURES}.workspace")))
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(
        outside,
        ["ticketry-hook"],
        "run `bun run features:sync` after adding a crate; the hook helper stays out"
    );
}

/// The application depends on the shared set, so whatever it asks for ships.
#[test]
fn the_shared_feature_set_asks_for_no_test_only_features() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("crates/foundation")
        .join(SHARED_FEATURES)
        .join("Cargo.toml");
    let source = fs::read_to_string(&manifest).expect("read the shared feature manifest");
    let offenders: Vec<&str> = source
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter(|line| {
            line.starts_with("tauri =")
                || ["\"mock\"", "\"test\"", "\"test-util\"", "\"test-support\""]
                    .iter()
                    .any(|feature| line.contains(feature))
        })
        .collect();
    assert!(
        offenders.is_empty(),
        "leave these to the crates that need them (`final-excludes` in \
         .config/hakari.toml):\n{}",
        offenders.join("\n")
    );
}
