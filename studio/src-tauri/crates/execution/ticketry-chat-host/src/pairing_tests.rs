use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use super::*;
use crate::DevEndpoint;

fn endpoint_with(dir: &Path, script: &str) -> DevEndpoint {
    let program = dir.join("mint.sh");
    std::fs::write(&program, format!("#!/bin/sh\n{script}\n")).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
    let file = dir.join("dev.json");
    std::fs::write(
        &file,
        serde_json::json!({
            "origin": "http://127.0.0.1:47313",
            "environmentId": "env",
            "bearerTokenFile": dir.join("token"),
            "pairingCommand": [program],
        })
        .to_string(),
    )
    .unwrap();
    DevEndpoint::from_file(&file).unwrap()
}

#[tokio::test]
async fn the_credential_is_read_and_encoded_for_a_fragment() {
    let dir = tempfile::tempdir().unwrap();
    let endpoint = endpoint_with(dir.path(), r#"echo '{"credential":"ab c+/="}'"#);
    let token = mint_pairing_token(&endpoint).await.unwrap();
    assert_eq!(token.expose_for_url_fragment(), "ab%20c%2B%2F%3D");
    assert_eq!(format!("{token:?}"), "PairingToken([redacted])");
}

#[tokio::test]
async fn a_failing_command_reports_its_status_only() {
    let dir = tempfile::tempdir().unwrap();
    let endpoint = endpoint_with(dir.path(), "echo secret-output; exit 3");
    let error = mint_pairing_token(&endpoint).await.unwrap_err();
    assert_eq!(error, PairingError::Failed { status: Some(3) });
    assert!(!error.to_string().contains("secret-output"));
}

#[tokio::test]
async fn output_without_a_credential_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let endpoint = endpoint_with(dir.path(), r#"echo '{"credential":""}'"#);
    assert_eq!(
        mint_pairing_token(&endpoint).await.unwrap_err(),
        PairingError::Unreadable
    );
}
