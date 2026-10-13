//! Disposable Git and provider trust for composed campaign launches.
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use ticketry_provider::{
    provider_contract, DirectoryTrustContext, DirectoryTrustInspection, DirectoryTrustPreparation,
    Provider,
};

pub struct PlacementEnvironment(Vec<(&'static str, Option<OsString>)>);
impl PlacementEnvironment {
    pub fn new(root: &Path) -> Self {
        let saved = ["CODEX_HOME", "MUXED_WORKTREES_DIR"]
            .into_iter()
            .map(|key| (key, std::env::var_os(key)))
            .collect();
        std::env::set_var("CODEX_HOME", root.join("codex-state"));
        std::env::set_var("MUXED_WORKTREES_DIR", root.join("run-checkouts"));
        Self(saved)
    }
}
impl Drop for PlacementEnvironment {
    fn drop(&mut self) {
        for (key, value) in &self.0 {
            match value {
                Some(value) => std::env::set_var(key, value),
                None => std::env::remove_var(key),
            }
        }
    }
}

pub fn module_checkout(root: &Path) -> PathBuf {
    let repository = root.join("module-checkout");
    if !repository.join(".git").exists() {
        std::fs::create_dir_all(&repository).unwrap();
        git(&repository, &["init", "-b", "main"]);
        git(
            &repository,
            &["config", "user.email", "fixture@example.test"],
        );
        git(&repository, &["config", "user.name", "Fixture"]);
        std::fs::write(repository.join("base.txt"), "committed base\n").unwrap();
        git(&repository, &["add", "."]);
        git(&repository, &["commit", "-m", "Fixture base"]);
    }
    let contract = provider_contract(Provider::Codex);
    let context = DirectoryTrustContext {
        directory: &repository,
        trust_file: None,
        executable: None,
    };
    match contract.inspect_directory_trust(context) {
        DirectoryTrustInspection::Trusted => {}
        DirectoryTrustInspection::ApprovalRequired(approval) => assert_eq!(
            contract.prepare_directory_trust(context, Some(&approval)),
            DirectoryTrustPreparation::Prepared
        ),
        other => panic!("disposable module trust failed: {other:?}"),
    }
    repository
}
pub fn git(root: &Path, args: &[&str]) -> String {
    let result = std::process::Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout).unwrap().trim().to_owned()
}
