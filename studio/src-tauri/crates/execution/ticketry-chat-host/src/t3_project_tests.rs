use super::*;
use crate::test_chat_fake::ChatFixture;

#[test]
fn the_project_id_is_stable_per_environment_and_folder() {
    let one = project_id_for("env-a", "/work/one");
    assert_eq!(one, project_id_for("env-a", "/work/one"));
    assert_ne!(one, project_id_for("env-b", "/work/one"));
    assert_ne!(one, project_id_for("env-a", "/work/two"));
    assert_eq!(one.len(), 36);
    assert_eq!(&one[14..15], "4");
}

#[test]
fn a_listed_live_project_is_found_by_its_root() {
    let listed = json!({"projects": [
        {"id": "gone", "workspaceRoot": "/w", "deletedAt": "2026-12-01T00:00:00Z"},
        {"id": "live", "workspaceRoot": "/w", "deletedAt": null},
    ]});
    assert_eq!(find_project(&listed, "/w").as_deref(), Some("live"));
    assert_eq!(find_project(&listed, "/other"), None);
}

#[tokio::test]
async fn a_folder_gets_one_project_however_often_it_is_asked() {
    let fixture = ChatFixture::start().await;
    let bearer = BearerToken::new("tok-project".into());
    let origin = fixture.server.origin();
    let first = ensure_project(&origin, &bearer, "env-fake", "/work/one")
        .await
        .unwrap();
    let again = ensure_project(&origin, &bearer, "env-fake", "/work/one")
        .await
        .unwrap();
    assert_eq!(first, again);
    assert_eq!(first, project_id_for("env-fake", "/work/one"));
    assert_eq!(fixture.chat.projects.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn an_unreachable_host_is_a_transport_error() {
    let bearer = BearerToken::new("tok-project".into());
    let error = ensure_project("http://127.0.0.1:9", &bearer, "env", "/w")
        .await
        .unwrap_err();
    assert!(matches!(error, ProjectError::Transport(_)), "{error:?}");
}

async fn create_answered(status: u16, body: &str) -> ProjectError {
    let fixture = ChatFixture::start().await;
    *fixture.chat.project_answer.lock().unwrap() = Some((status, body.to_owned()));
    let bearer = BearerToken::new("tok-project".into());
    ensure_project(&fixture.server.origin(), &bearer, "env-fake", "/work/one")
        .await
        .unwrap_err()
}

#[tokio::test]
async fn a_server_error_auth_or_rate_answer_leaves_the_outcome_unknown() {
    for status in [500, 503, 401, 403, 408, 429] {
        let error = create_answered(status, r#"{"message":"busy"}"#).await;
        assert!(
            matches!(error, ProjectError::Transport(_)),
            "{status}: {error:?}"
        );
    }
}

#[tokio::test]
async fn an_unreadable_refusal_leaves_the_outcome_unknown() {
    let error = create_answered(422, "not json").await;
    assert!(matches!(error, ProjectError::Transport(_)), "{error:?}");
}

#[tokio::test]
async fn a_validation_or_conflict_answer_is_a_refusal() {
    for status in [400, 404, 409, 422] {
        let error = create_answered(status, r#"{"message":"bad root"}"#).await;
        assert_eq!(error, ProjectError::Rejected("bad root".into()), "{status}");
    }
}
