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
fn an_older_snapshot_has_no_settlement_fields() {
    let SnapshotRead::Present(snapshot) = snapshot_from_answer(200, &snapshot("null", "null"))
    else {
        panic!("older snapshot did not parse");
    };
    let thread = snapshot.projection.thread;
    assert_eq!(thread.settled_override, None);
    assert_eq!(thread.settled_at, None);
    assert_eq!(thread.unsettled_at, None);
    assert!(!thread.is_settled());
}

#[test]
fn a_null_override_does_not_read_as_settled() {
    let body = br#"{"projection":{"thread":{"settledOverride":null,"settledAt":null,"unsettledAt":null}}}"#;
    let SnapshotRead::Present(snapshot) = snapshot_from_answer(200, body) else {
        panic!("snapshot with a null override did not parse");
    };
    assert!(!snapshot.projection.thread.is_settled());
}

#[test]
fn the_settle_and_unsettle_recordings_keep_their_overrides_and_timestamps() {
    const RECORDING: &str = include_str!(
        "../../../../../../docs/plans/2026-12-07-t3-chat-host-phase0/frames/settle.ndjson"
    );
    for (line, override_value, settled_at, unsettled_at, is_settled) in [
        (22, "settled", Some("2026-12-09T20:08:07.486Z"), None, true),
        (40, "active", None, Some("2026-12-09T20:08:07.549Z"), false),
    ] {
        let entry: serde_json::Value =
            serde_json::from_str(RECORDING.lines().nth(line - 1).unwrap()).unwrap();
        assert_eq!(entry["dir"], "http<");
        assert_eq!(entry["status"], 200);
        let body = serde_json::to_vec(&entry["body"]).unwrap();
        let SnapshotRead::Present(snapshot) = snapshot_from_answer(200, &body) else {
            panic!("recorded snapshot on line {line} did not parse");
        };
        let thread = snapshot.projection.thread;
        assert_eq!(thread.settled_override.as_deref(), Some(override_value));
        assert_eq!(thread.settled_at.as_deref(), settled_at);
        assert_eq!(thread.unsettled_at.as_deref(), unsettled_at);
        assert_eq!(thread.is_settled(), is_settled);
        assert_eq!(thread.closure(), ThreadClosure::Open);
    }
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

const SNAPSHOTS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../../../docs/plans/2026-12-07-t3-chat-host-phase0/snapshots"
);

/// `codex-shell-after.json` is a list of thread summaries, not a snapshot.
/// `delegation-0.1.14.json` is a request with three trimmed projections
/// (CDN-4086), read by `test_delegation_fixture.rs`.
const NOT_SNAPSHOTS: &[&str] = &["codex-shell-after.json", "delegation-0.1.14.json"];

#[test]
fn every_phase_zero_snapshot_parses_with_its_runs_and_requests() {
    let mut read = 0;
    for entry in std::fs::read_dir(SNAPSHOTS).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if NOT_SNAPSHOTS.contains(&name.as_str()) {
            continue;
        }
        let body = std::fs::read(&path).unwrap();
        let SnapshotRead::Present(snapshot) = snapshot_from_answer(200, &body) else {
            panic!("{name} did not parse");
        };
        assert!(snapshot.sequence > 0, "{name}");
        assert!(!snapshot.projection.runs.is_empty(), "{name}");
        for run in &snapshot.projection.runs {
            assert!(run.ordinal > 0 && run.requested_at.is_some(), "{name}");
            assert!(
                !matches!(run.status, RunStatus::Other(_) | RunStatus::Unknown),
                "{name}: {:?}",
                run.status
            );
            assert_eq!(run.status.is_final(), run.completed_at.is_some(), "{name}");
        }
        for request in &snapshot.projection.runtime_requests {
            assert!(!matches!(request.status, RequestStatus::Other(_)), "{name}");
            assert!(request.created_at.is_some(), "{name}");
        }
        read += 1;
    }
    assert!(read >= 20, "read {read} snapshots");
}

#[test]
fn an_approval_cancelled_by_a_restart_reads_as_cancelled_and_not_resumable() {
    let body = std::fs::read(format!("{SNAPSHOTS}/approval-after-th-appro.json")).unwrap();
    let SnapshotRead::Present(snapshot) = snapshot_from_answer(200, &body) else {
        panic!("did not parse");
    };
    let request = &snapshot.projection.runtime_requests[0];
    assert_eq!(request.status, RequestStatus::Cancelled);
    assert_eq!(request.kind, "file-change");
    assert_eq!(
        request.response_capability.as_ref().unwrap()["type"],
        "not_resumable"
    );
    assert_eq!(snapshot.projection.runs[0].status, RunStatus::Cancelled);
    assert_eq!(snapshot.projection.thread.closure(), ThreadClosure::Open);
}

#[test]
fn unknown_statuses_stay_open() {
    assert_eq!(
        RunStatus::from("paused".to_owned()),
        RunStatus::Other("paused".into())
    );
    assert_eq!(
        RunStatus::from("rolled_back".to_owned()),
        RunStatus::RolledBack
    );
    assert!(!RunStatus::Other("paused".into()).is_final());
}
