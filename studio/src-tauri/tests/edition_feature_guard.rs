use std::fs;
use std::path::{Path, PathBuf};

/// CODING-2866: the feature name is assembled so this guard's own source never
/// spells the quoted feature literal its source scan searches for.
const FEATURE: &str = concat!("edition", "-core");

fn forward() -> String {
    format!("{FEATURE} = [\"ticketry-edition/{FEATURE}\"]")
}

fn allowed_manifests() -> Vec<(String, String)> {
    vec![
        (
            "ticketry".to_owned(),
            format!("[features]\n{}\n", forward()),
        ),
        (
            "ticketry-dev-tools".to_owned(),
            format!("[features]\n{}\n", forward()),
        ),
        (
            "ticketry-edition".to_owned(),
            format!("# Reads `{FEATURE}`.\n[features]\n{FEATURE} = []\n"),
        ),
    ]
}

fn workspace_manifests(package_root: &Path) -> Vec<(String, String)> {
    let mut manifests = vec![(
        "ticketry".to_owned(),
        read(&package_root.join("Cargo.toml")),
    )];
    let mut crate_manifests: Vec<PathBuf> = read_dirs(&package_root.join("crates"))
        .flat_map(|tier| read_dirs(&tier))
        .map(|crate_path| crate_path.join("Cargo.toml"))
        .filter(|manifest| manifest.is_file())
        .collect();
    crate_manifests.sort();
    for manifest in crate_manifests {
        let name = manifest
            .parent()
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            .expect("crate directory has a UTF-8 name")
            .to_owned();
        manifests.push((name, read(&manifest)));
    }
    manifests
}

fn read_dirs(directory: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(directory)
        .unwrap_or_else(|error| panic!("read {}: {error}", directory.display()))
        .map(|entry| entry.expect("read directory entry").path())
        .filter(|path| path.is_dir())
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

/// CODING-2851, CODING-2866: `ticketry-edition` alone declares and reads
/// `edition-core`; the root package and the developer tools only forward it.
#[test]
fn only_the_edition_crate_reads_the_edition_feature() {
    let package_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let manifests = workspace_manifests(package_root);
    for (allowed, _) in allowed_manifests() {
        assert!(
            manifests.iter().any(|(name, _)| *name == allowed),
            "{allowed} manifest was not found"
        );
    }
    let violations = manifest_feature_violations(&manifests);
    assert!(
        violations.is_empty(),
        "only ticketry, ticketry-dev-tools and ticketry-edition may name {FEATURE}:\n{}",
        violations.join("\n")
    );

    let readers = edition_feature_readers(package_root);
    assert!(
        readers.is_empty(),
        "only ticketry-edition may test the {FEATURE} feature:\n{}",
        readers
            .iter()
            .map(|path| path.display().to_string())
            .collect::<Vec<_>>()
            .join("\n")
    );
}

fn plant(root: &Path, relative: &str, source: &str) -> PathBuf {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().expect("planted file has a parent")).expect("create dirs");
    fs::write(&path, source).expect("write planted file");
    path
}

/// CODING-2866: the allowed manifests alone produce no violation.
#[test]
fn manifest_guard_accepts_the_allowed_declarations() {
    assert_eq!(
        manifest_feature_violations(&allowed_manifests()),
        Vec::<String>::new()
    );
}

/// CODING-2866: another crate declaring its own `edition-core` is caught.
#[test]
fn manifest_guard_rejects_a_planted_declaration() {
    let mut manifests = allowed_manifests();
    manifests.push((
        "ticketry-mcp".to_owned(),
        format!("[features]\n{FEATURE} = []\n"),
    ));
    let violations = manifest_feature_violations(&manifests);
    assert_eq!(violations.len(), 1, "{violations:?}");
    assert!(violations[0].contains("ticketry-mcp"), "{violations:?}");
}

/// CODING-2866: another crate forwarding `edition-core`, by feature or by
/// enabling it on its dependency, is caught.
#[test]
fn manifest_guard_rejects_a_planted_forward() {
    for planted in [
        format!("[features]\n{}\n", forward()),
        format!("[dependencies]\nticketry-edition = {{ workspace = true, features = [\"{FEATURE}\"] }}\n"),
    ] {
        let mut manifests = allowed_manifests();
        manifests.push(("ticketry-settings".to_owned(), planted.clone()));
        let violations = manifest_feature_violations(&manifests);
        assert_eq!(violations.len(), 1, "{planted}: {violations:?}");
        assert!(violations[0].contains("ticketry-settings"), "{violations:?}");
    }
}

/// CODING-2866: an allowed manifest that changes its declaration, or enables
/// the feature on its dependency unconditionally, is caught too.
#[test]
fn manifest_guard_rejects_a_changed_allowed_manifest() {
    let mut manifests = allowed_manifests();
    manifests[0].1.push_str(&format!(
        "[dependencies]\nticketry-edition = {{ workspace = true, features = [\"{FEATURE}\"] }}\n"
    ));
    let violations = manifest_feature_violations(&manifests);
    assert_eq!(violations.len(), 1, "{violations:?}");
    assert!(violations[0].starts_with("ticketry:"), "{violations:?}");
}

/// CODING-2866: a `cfg` attribute or `cfg!` read anywhere outside the
/// edition crate — in `src/`, another crate, or the root package `tests/` —
/// is caught; the edition crate's own reads are not.
#[test]
fn source_guard_rejects_planted_feature_reads() {
    let package = tempfile::tempdir().expect("create temp package root");
    let root = package.path();
    plant(
        root,
        "crates/foundation/ticketry-edition/src/lib.rs",
        &format!("#[cfg(feature = \"{FEATURE}\")]\npub const CORE: bool = true;\n"),
    );
    plant(root, "src/lib.rs", "pub fn clean() {}\n");
    let planted = [
        plant(
            root,
            "src/edition_switch.rs",
            &format!("#[cfg(feature = \"{FEATURE}\")]\nfn core() {{}}\n"),
        ),
        plant(
            root,
            "crates/surfaces/ticketry-mcp/src/tools.rs",
            &format!("fn core() -> bool {{ cfg!(feature = \"{FEATURE}\") }}\n"),
        ),
        plant(
            root,
            "tests/core_only.rs",
            &format!("#[cfg(feature = \"{FEATURE}\")]\n#[test]\nfn core() {{}}\n"),
        ),
    ];
    plant(
        root,
        "crates/surfaces/ticketry-mcp/target/debug/build.rs",
        &format!("#[cfg(feature = \"{FEATURE}\")]\nfn ignored() {{}}\n"),
    );

    let mut expected = planted.to_vec();
    expected.sort();
    assert_eq!(edition_feature_readers(root), expected);
}

/// CODING-2866: a clean package yields no readers.
#[test]
fn source_guard_accepts_a_clean_package() {
    let package = tempfile::tempdir().expect("create temp package root");
    let root = package.path();
    plant(root, "src/lib.rs", "pub fn clean() {}\n");
    plant(root, "tests/clean.rs", "#[test]\nfn clean() {}\n");
    assert_eq!(edition_feature_readers(root), Vec::<PathBuf>::new());
}

/// CODING-2866: manifests that name `edition-core` other than the declaring
/// edition crate and the root and developer-tools forwards. Each allowed
/// manifest's uncommented mentions must equal its single expected line, so a
/// dependency entry that enables the feature is a violation too.
fn manifest_feature_violations(manifests: &[(String, String)]) -> Vec<String> {
    let edition_declaration = format!("{FEATURE} = []");
    let mut violations = Vec::new();
    for (name, source) in manifests {
        let declarations: Vec<String> = source
            .lines()
            .map(str::trim)
            .filter(|line| !line.starts_with('#') && line.contains(FEATURE))
            .map(str::to_owned)
            .collect();
        let expected = match name.as_str() {
            "ticketry" | "ticketry-dev-tools" => Some(vec![forward()]),
            "ticketry-edition" => Some(vec![edition_declaration.clone()]),
            _ => None,
        };
        match expected {
            Some(expected) if declarations != expected => violations.push(format!(
                "{name}: expected {expected:?}, found {declarations:?}"
            )),
            None if source.contains(FEATURE) => {
                violations.push(format!("{name}: names {FEATURE}: {declarations:?}"))
            }
            _ => {}
        }
    }
    violations
}

/// CODING-2866: `.rs` files under the package root's `src/`, `crates/` and
/// `tests/` that test `edition-core`, outside the edition crate and `target/`.
fn edition_feature_readers(package_root: &Path) -> Vec<PathBuf> {
    let edition_crate = package_root.join("crates/foundation/ticketry-edition");
    let needle = format!("\"{FEATURE}\"");
    let mut readers = Vec::new();
    for directory in ["src", "crates", "tests"].map(|name| package_root.join(name)) {
        if directory.is_dir() {
            collect_feature_readers(&directory, &edition_crate, &needle, &mut readers);
        }
    }
    readers.sort();
    readers
}

fn collect_feature_readers(
    directory: &Path,
    edition_crate: &Path,
    needle: &str,
    readers: &mut Vec<PathBuf>,
) {
    for entry in fs::read_dir(directory)
        .unwrap_or_else(|error| panic!("read {}: {error}", directory.display()))
    {
        let path = entry.expect("read source entry").path();
        if path == edition_crate || path.ends_with("target") {
            continue;
        }
        if path.is_dir() {
            collect_feature_readers(&path, edition_crate, needle, readers);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            let source = fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
            if source.contains(needle) {
                readers.push(path);
            }
        }
    }
}
