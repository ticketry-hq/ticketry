use tauri::http::Method;

use super::fake_mac::{FakeMac, TOKEN};
use super::Phone;
use crate::document_scheme::respond;

#[tokio::test]
async fn a_documents_address_reads_the_mac_signed_and_shows_no_sign_in() {
    let mac = FakeMac::start().await;
    let phone = Phone::paired(&mac).await;
    mac.serves_file("text/markdown", "digest-1", "# Plan");
    let pairing = mac.calls().len();

    for (address, asked) in [
        (
            "/doc-1/a%20picture/dot.svg",
            "/documents/doc-1/a%20picture/dot.svg",
        ),
        ("/attachments/file-1", "/attachments/file-1"),
    ] {
        let response = respond(&phone.session, &Method::GET, address).await;
        let heard = mac.heard().pop().unwrap();
        assert_eq!(heard.call, format!("GET /phone-link{asked}"));
        assert_eq!(heard.protocol.as_deref(), Some("3"));
        let signed = format!("Bearer {TOKEN}");
        assert_eq!(heard.authorization.as_deref(), Some(signed.as_str()));

        assert_eq!(response.status(), 200);
        assert_eq!(response.headers()["content-type"], "text/markdown");
        assert_eq!(response.headers()["etag"], "digest-1");
        assert_eq!(
            response.headers()["content-security-policy"],
            "sandbox allow-scripts"
        );
        assert_eq!(response.body(), b"# Plan");
        let shown = format!("{response:?}");
        assert!(!shown.contains(TOKEN) && !shown.contains(&mac.address));
    }
    assert_eq!(mac.calls().len(), pairing + 2);
}

#[tokio::test]
async fn a_documents_address_reaches_files_and_nothing_else() {
    let mac = FakeMac::start().await;
    let phone = Phone::paired(&mac).await;
    let asked = mac.calls().len();
    for address in [
        "/",
        "/attachments/",
        "/../graphql",
        "/doc-1/../../runs/run-1/conversation",
        "/doc-1/%2e%2e/%2e%2e/hello",
        "/attachments/../hello",
        "/doc-1/..\\..\\hello",
    ] {
        let response = respond(&phone.session, &Method::GET, address).await;
        assert_eq!(response.status(), 404, "{address}");
        assert!(response.body().is_empty());
    }
    let write = respond(&phone.session, &Method::POST, "/doc-1/SPEC.md").await;
    assert_eq!(write.status(), 404);
    assert_eq!(mac.calls().len(), asked);
}

#[tokio::test]
async fn a_missing_file_differs_from_a_mac_that_does_not_answer() {
    let mac = FakeMac::start().await;
    let phone = Phone::paired(&mac).await;
    let refused = r#"{"code":"file_not_found","message":"This Mac has no such file."}"#;
    for (answer, shown) in [(404, 404), (401, 401), (426, 426), (502, 504)] {
        mac.answers(answer, if answer == 502 { "" } else { refused });
        let response = respond(&phone.session, &Method::GET, "/doc-1/SPEC.md").await;
        assert_eq!(response.status(), shown);
        assert!(response.body().is_empty());
    }
    let unpaired = respond(&Phone::new().session, &Method::GET, "/doc-1/SPEC.md").await;
    assert_eq!(unpaired.status(), 401);
}
