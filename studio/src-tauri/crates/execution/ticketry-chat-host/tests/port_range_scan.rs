//! Plan D19: the ports where the user's real T3 Code listens appear in
//! Ticketry's Rust code only where they are allowed. The scan walks every
//! `.rs` file under `studio/src-tauri/crates`, skips comment lines, and fails
//! on any number in the range outside the allowed files. The range is
//! computed here, so this file never holds it.

use std::path::{Path, PathBuf};

/// T3 Code's port search, from its first port.
fn t3_code_ports() -> std::ops::RangeInclusive<u32> {
    let first = 3700 + 73;
    first..=first + 10
}

/// The only files that may name a port in the range outside comments
/// (relative to `crates/`): the desktop's named constant (plan S9).
const ALLOWED: &[&str] = &["app/ticketry-desktop/src/desktop/t3_code_search_ports.rs"];

fn rust_files(directory: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|name| name == "target") {
                continue;
            }
            rust_files(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
}

/// Every whole number on `line` that falls in the range.
fn ports_on(line: &str) -> Vec<u32> {
    line.split(|c: char| !c.is_ascii_digit())
        .filter(|digits| !digits.is_empty() && digits.len() <= 5)
        .filter_map(|digits| digits.parse::<u32>().ok())
        .filter(|number| t3_code_ports().contains(number))
        .collect()
}

#[test]
fn t3_code_ports_appear_only_where_allowed() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let crates = crates.canonicalize().unwrap();
    let mut files = Vec::new();
    rust_files(&crates, &mut files);
    assert!(files.len() > 100, "the scan found the crates");
    let mut hits = Vec::new();
    for file in files {
        let relative = file.strip_prefix(&crates).unwrap().to_string_lossy().into_owned();
        if ALLOWED.contains(&relative.as_str()) {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        for (index, line) in text.lines().enumerate() {
            let code = line.trim_start();
            if code.starts_with("//") {
                continue;
            }
            if !ports_on(code).is_empty() {
                hits.push(format!("{relative}:{}", index + 1));
            }
        }
    }
    assert!(hits.is_empty(), "T3 Code's ports named outside the allowed files: {hits:?}");
}

#[test]
fn the_scan_reads_whole_numbers_only() {
    let first = 3700 + 73;
    assert_eq!(ports_on(&format!("let port = {first};")), [first]);
    assert!(ports_on(&format!("let port = {}1;", first)).is_empty());
    assert!(ports_on("let port = 47340;").is_empty());
}
