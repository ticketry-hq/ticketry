use super::*;

fn write(json: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("agent-chat-dev.json");
    std::fs::write(&path, json).unwrap();
    (dir, path)
}

const VALID: &str = r#"{
  "origin": "http://127.0.0.1:47313/",
  "environmentId": "bd74c290-b7f0-4a05-99c7-6df315954b43",
  "threads": { "run-1": "g1c-cl-r1" },
  "bearerTokenFile": "/secret/session.token",
  "pairingCommand": ["/bin/mint", "--json"]
}"#;

#[test]
fn a_valid_file_reads_its_endpoint_and_threads() {
    let (_dir, path) = write(VALID);
    let endpoint = DevEndpoint::from_file(&path).unwrap();
    assert_eq!(endpoint.origin(), "http://127.0.0.1:47313");
    assert_eq!(endpoint.thread_for_run("run-1"), Some("g1c-cl-r1"));
    assert_eq!(endpoint.thread_for_run("run-2"), None);
    assert_eq!(
        endpoint.thread_path("g1c-cl-r1"),
        "/bd74c290-b7f0-4a05-99c7-6df315954b43/g1c-cl-r1"
    );
}

#[test]
fn the_public_view_and_debug_carry_no_secret_reference() {
    let (_dir, path) = write(VALID);
    let endpoint = DevEndpoint::from_file(&path).unwrap();
    let public = serde_json::to_string(&endpoint.public_view()).unwrap();
    let debug = format!("{endpoint:?}");
    for text in [public, debug] {
        assert!(!text.contains("session.token"), "{text}");
        assert!(!text.contains("/bin/mint"), "{text}");
    }
}

#[test]
fn only_a_loopback_http_origin_is_accepted() {
    for origin in [
        "https://127.0.0.1:1",
        "http://example.com:80",
        "http://127.0.0.1",
        "http://127.0.0.1:0",
    ] {
        let (_dir, path) = write(&VALID.replace("http://127.0.0.1:47313/", origin));
        let error = DevEndpoint::from_file(&path).unwrap_err();
        assert!(
            matches!(
                error,
                DevEndpointError::Invalid {
                    field: "origin",
                    ..
                }
            ),
            "{origin}: {error}"
        );
    }
}

#[test]
fn thread_ids_must_be_single_path_segments() {
    let (_dir, path) = write(&VALID.replace("g1c-cl-r1", "../pair"));
    assert!(matches!(
        DevEndpoint::from_file(&path).unwrap_err(),
        DevEndpointError::Invalid {
            field: "threads",
            ..
        }
    ));
}

#[test]
fn a_delegated_child_id_is_accepted_and_encoded_as_one_segment() {
    let child = "thread:delegated-task:ticketry-delegate%3A7f0c";
    let (_dir, path) = write(&VALID.replace("g1c-cl-r1", child));
    let endpoint = DevEndpoint::from_file(&path).unwrap();
    assert_eq!(endpoint.thread_for_run("run-1"), Some(child));
    assert_eq!(
        endpoint.thread_path(child),
        "/bd74c290-b7f0-4a05-99c7-6df315954b43/\
         thread%3Adelegated-task%3Aticketry-delegate%253A7f0c"
    );
}

#[test]
fn a_malformed_file_never_echoes_its_contents() {
    let (_dir, path) = write(r#"{"origin": "http://127.0.0.1:1", "secretish": "s3cr3t"}"#);
    let error = DevEndpoint::from_file(&path).unwrap_err().to_string();
    assert!(!error.contains("s3cr3t"), "{error}");
}

#[test]
fn origin_matching_is_exact() {
    let (_dir, path) = write(VALID);
    let endpoint = DevEndpoint::from_file(&path).unwrap();
    assert!(endpoint.is_on_origin("http://127.0.0.1:47313/x/y"));
    assert!(endpoint.is_on_origin("http://127.0.0.1:47313"));
    assert!(!endpoint.is_on_origin("http://127.0.0.1:473130/x"));
    assert!(!endpoint.is_on_origin("http://127.0.0.1:47313.evil/x"));
    assert!(!endpoint.is_on_origin("https://127.0.0.1:47313/x"));
}
