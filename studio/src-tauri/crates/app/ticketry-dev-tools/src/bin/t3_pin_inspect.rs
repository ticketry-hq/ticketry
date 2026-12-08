//! Development-only: prints a T3 release archive's pin facts, computed with
//! the installer's own entry policy and tree digest, for the pin-upgrade
//! script (D-49). Writes nothing and runs nothing from the archive; any
//! refused entry exits non-zero. Never shipped.
//!
//! Usage: `t3-pin-inspect <archive.tar.gz> <root folder name>`

use std::path::Path;
use std::process::ExitCode;

const EXECUTABLE: &str = "t3";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [archive, root] = arguments.as_slice() else {
        eprintln!("usage: t3-pin-inspect <archive.tar.gz> <root folder name>");
        return ExitCode::from(2);
    };
    match inspect(Path::new(archive), root) {
        Ok(facts) => {
            println!("{facts}");
            ExitCode::SUCCESS
        }
        Err(reason) => {
            eprintln!("t3-pin-inspect: {reason}");
            ExitCode::FAILURE
        }
    }
}

fn inspect(archive: &Path, root: &str) -> Result<serde_json::Value, String> {
    let (bytes, sha256, listing) = ticketry_chat_host::inspect_release_archive(archive, root)?;
    let executable_sha256 = listing
        .file_sha256(EXECUTABLE)
        .ok_or_else(|| format!("the archive has no {root}/{EXECUTABLE}"))?;
    Ok(serde_json::json!({
        "bytes": bytes,
        "sha256": sha256,
        "root": root,
        "files": listing.files(),
        "directories": listing.directories(),
        "treeBytes": listing.bytes(),
        "digest": listing.digest(),
        "executableSha256": executable_sha256,
    }))
}
