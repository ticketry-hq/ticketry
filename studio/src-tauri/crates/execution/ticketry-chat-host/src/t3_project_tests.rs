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
