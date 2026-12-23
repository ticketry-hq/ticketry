//! Refuses to build with settings that differ from the checked-in ones.
//!
//! Every crate except the hook helper depends on this one, so this runs before
//! any workspace build: from a terminal, a script, CI or another worktree.

use std::env;

const HELP: &str = "\
Ticketry builds use only the settings checked in to studio/src-tauri/Cargo.toml.
Any other combination compiles and keeps a second copy of the whole workspace.
Unset the variable and run the command again. To change a setting for everyone,
edit [profile.dev] or [profile.release] there. To free disk: bun run target:prune";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    for name in ["CARGO_INCREMENTAL", "CARGO_ENCODED_RUSTFLAGS", "CI"] {
        println!("cargo:rerun-if-env-changed={name}");
    }
    let overrides: Vec<String> = env::vars_os()
        .filter_map(|(name, value)| {
            let name = name.into_string().ok()?;
            is_override(&name, &value.to_string_lossy()).then_some(name)
        })
        .collect();
    if !overrides.is_empty() {
        eprintln!(
            "\nOverridden build settings: {}\n{HELP}\n",
            overrides.join(", ")
        );
        std::process::exit(1);
    }
}

fn is_override(name: &str, value: &str) -> bool {
    match name {
        // CI starts from nothing, so an incremental cache is only dead weight.
        "CARGO_INCREMENTAL" => env::var_os("CI").is_none(),
        // Cargo passes every source of compiler flags on in this one.
        "CARGO_ENCODED_RUSTFLAGS" => !value.is_empty(),
        _ => name.starts_with("CARGO_PROFILE_"),
    }
}
