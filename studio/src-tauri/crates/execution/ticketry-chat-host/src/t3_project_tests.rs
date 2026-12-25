use super::*;
use crate::test_chat_fake::ChatFixture;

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
    let first = ensure_project(&origin, &bearer, "/work/one").await.unwrap();
    let again = ensure_project(&origin, &bearer, "/work/one").await.unwrap();
    assert_eq!(first, again);
    assert_eq!(fixture.chat.projects.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_folder_whose_project_was_deleted_in_t3_gets_a_new_one() {
    let fixture = ChatFixture::start().await;
    let bearer = BearerToken::new("tok-project".into());
    let origin = fixture.server.origin();
    let mut seen = Vec::new();
    for _ in 0..3 {
        let project = ensure_project(&origin, &bearer, "/work/one").await.unwrap();
        assert!(!seen.contains(&project), "{project} was deleted");
        seen.push(project);
        fixture.chat.delete_project("/work/one");
    }
}

#[tokio::test]
async fn launches_racing_for_a_folder_share_one_project() {
    let fixture = ChatFixture::start().await;
    let bearer = BearerToken::new("tok-project".into());
    let origin = fixture.server.origin();
    let ask = || ensure_project(&origin, &bearer, "/work/one");
    let (one, two, three) = futures_util::future::join3(ask(), ask(), ask()).await;
    let one = one.unwrap();
    assert_eq!((&one, &one), (&two.unwrap(), &three.unwrap()));
    assert_eq!(fixture.chat.projects.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn an_unreachable_host_is_a_transport_error() {
    let bearer = BearerToken::new("tok-project".into());
    let error = ensure_project("http://127.0.0.1:9", &bearer, "/w")
        .await
        .unwrap_err();
    assert!(matches!(error, ProjectError::Transport(_)), "{error:?}");
}

async fn create_answered(status: u16, body: &str) -> ProjectError {
    let fixture = ChatFixture::start().await;
    *fixture.chat.project_answer.lock().unwrap() = Some((status, body.to_owned()));
    let bearer = BearerToken::new("tok-project".into());
    ensure_project(&fixture.server.origin(), &bearer, "/work/one")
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
        for body in [r#"{"message":"bad root"}"#, r#"{"reason":"bad root"}"#] {
            let error = create_answered(status, body).await;
            let expected = "T3 Code did not add /work/one as a project (bad root). \
                            Add the folder in T3 Code, then try again.";
            assert_eq!(error, ProjectError::Rejected(expected.into()), "{status}");
        }
    }
}
