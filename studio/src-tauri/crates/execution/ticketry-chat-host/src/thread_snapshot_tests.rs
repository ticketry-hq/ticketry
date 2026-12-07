use super::*;
use crate::DevEndpoint;

fn snapshot(archived: &str, deleted: &str) -> Vec<u8> {
    format!(
        r#"{{"snapshotSequence":7,"projection":{{"thread":{{"id":"t","projectId":"p","title":"x","archivedAt":{archived},"deletedAt":{deleted}}},"runs":[],"messages":[]}}}}"#
    )
    .into_bytes()
}

#[test]
fn a_live_thread_is_present() {
    assert_eq!(
        standing_from_answer(200, &snapshot("null", "null")),
        ThreadStanding::Present
    );
}

#[test]
fn archived_and_deleted_are_read_from_their_timestamps() {
    let at = "\"2026-12-07T10:00:00.000Z\"";
    assert_eq!(
        standing_from_answer(200, &snapshot(at, "null")),
        ThreadStanding::Archived
    );
    assert_eq!(
        standing_from_answer(200, &snapshot("null", at)),
        ThreadStanding::Deleted
    );
    assert_eq!(
        standing_from_answer(200, &snapshot(at, at)),
        ThreadStanding::Deleted
    );
}

#[test]
fn the_phase_zero_not_found_answer_is_missing() {
    let body = br#"{"_tag":"EnvironmentResourceNotFoundError","code":"not_found","reason":"thread_not_found"}"#;
    assert_eq!(standing_from_answer(404, body), ThreadStanding::Missing);
}

#[test]
fn anything_else_is_unreachable() {
    assert_eq!(
        standing_from_answer(404, b"{}"),
        ThreadStanding::Unreachable
    );
    assert_eq!(
        standing_from_answer(401, b"{}"),
        ThreadStanding::Unreachable
    );
    assert_eq!(
        standing_from_answer(200, b"not json"),
        ThreadStanding::Unreachable
    );
}

#[tokio::test]
async fn a_missing_token_file_is_unreachable_without_a_request() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("dev.json");
    std::fs::write(
        &file,
        serde_json::json!({
            "origin": "http://127.0.0.1:9",
            "environmentId": "env",
            "bearerTokenFile": dir.path().join("absent"),
            "pairingCommand": ["/bin/true"],
        })
        .to_string(),
    )
    .unwrap();
    let endpoint = DevEndpoint::from_file(&file).unwrap();
    assert_eq!(
        fetch_thread_standing(&endpoint, "t").await,
        ThreadStanding::Unreachable
    );
}
