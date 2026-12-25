//! A document's folder and an attachment, read by a paired phone from a real
//! board: what is served, and that nothing else is.

use std::path::{Path, PathBuf};

use reqwest::{Method, Response};
use serde_json::{json, Value};
use ticketry_work_management::{create_attachment, AttachmentStorage, CreateAttachment};

use super::link_fixture::{answer, Phone};
use super::real_board::{field, module, ticket, RealBoard};

struct Files {
    /// The design folder of the one ticket.
    folder: PathBuf,
    ticket: String,
    spec: String,
    design: String,
}

/// A ticket with a Markdown document, a design and what the design shows.
async fn files(board: &RealBoard, phone: &Phone<'_>) -> Files {
    let module = module(phone, board.folder.path()).await;
    let ticket = ticket(phone, &module).await;
    let rows = field(
        phone,
        "worktrackerIssue",
        "query($id:String!){worktrackerIssue(filters:{id:{eq:$id}}){nodes{sequenceId}}}",
        json!({"id":ticket.replace('-', "")}),
    )
    .await;
    let number = match &rows["nodes"][0]["sequenceId"] {
        Value::String(number) => number.clone(),
        number => number.to_string(),
    };
    let folder = board.folder.path().join(format!(
        "spec/sample-module--{}/T{number}--sample-ticket",
        &module.id.replace('-', "")[..8]
    ));
    std::fs::create_dir_all(folder.join("a picture")).unwrap();
    std::fs::write(folder.join("SPEC.md"), "# Plan\n").unwrap();
    std::fs::write(folder.join("design.html"), "<h1>Design</h1>").unwrap();
    std::fs::write(folder.join("a picture/dot.svg"), "<svg/>").unwrap();
    std::fs::write(folder.join("notes.bin"), "raw").unwrap();
    let listed = field(
        phone,
        "refresh_task_document_registry",
        "mutation($t:String!,$p:String!,$m:String!){refresh_task_document_registry(task_id:$t,project_id:$p,module_id:$m){id relPath}}",
        json!({"t":ticket,"p":module.project,"m":module.id}),
    )
    .await;
    let id = |name: &str| {
        let rows = listed.as_array().unwrap();
        let row = rows.iter().find(|row| row["relPath"] == name);
        row.unwrap_or_else(|| panic!("{name} in {listed}"))["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    Files {
        folder,
        ticket,
        spec: id("SPEC.md"),
        design: id("design.html"),
    }
}

async fn read(phone: &Phone<'_>, path: &str) -> Response {
    let request = phone.link.call(Method::GET, path);
    request.bearer_auth(&phone.token).send().await.unwrap()
}

fn header<'a>(response: &'a Response, name: &str) -> &'a str {
    response.headers()[name].to_str().unwrap()
}

/// The one refusal, which names no place on the Mac.
async fn assert_no_such_file(phone: &Phone<'_>, path: &str, mac: &Path) {
    let (status, refused) = answer(read(phone, path).await).await;
    assert_eq!(
        (status, &refused["code"]),
        (404, &json!("file_not_found")),
        "{path}"
    );
    assert!(!refused.to_string().contains(mac.to_str().unwrap()));
}

#[tokio::test]
async fn a_documents_folder_is_read_and_nothing_beside_it() {
    let board = RealBoard::open().await;
    let phone = board.link.paired().await;
    let files = files(&board, &phone).await;

    let spec = read(&phone, &format!("/documents/{}/SPEC.md", files.spec)).await;
    assert_eq!(spec.status(), 200);
    assert_eq!(header(&spec, "content-type"), "text/markdown");
    assert_eq!(header(&spec, "cache-control"), "no-store");
    assert_eq!(header(&spec, "etag").len(), 64, "the digest a save names");
    assert_eq!(spec.text().await.unwrap(), "# Plan\n");

    let design = read(&phone, &format!("/documents/{}/design.html", files.design)).await;
    assert_eq!(header(&design, "content-type"), "text/html");
    assert_eq!(
        header(&design, "content-security-policy"),
        "sandbox allow-scripts"
    );
    let picture = format!("/documents/{}/a%20picture/dot.svg", files.design);
    let picture = read(&phone, &picture).await;
    assert_eq!(header(&picture, "content-type"), "image/svg+xml");

    let outside = files.folder.parent().unwrap().join("secret.md");
    std::fs::write(&outside, "secret").unwrap();
    std::os::unix::fs::symlink(&outside, files.folder.join("linked.md")).unwrap();
    for path in [
        "nothing-known/SPEC.md".to_owned(),
        format!("{}/absent.md", files.spec),
        format!("{}/notes.bin", files.spec),
        format!("{}/a%20picture", files.spec),
        format!("{}/..%2Fsecret.md", files.spec),
        format!("{}/linked.md", files.spec),
        format!("{}/%2Fetc%2Fhosts", files.spec),
    ] {
        assert_no_such_file(&phone, &format!("/documents/{path}"), board.folder.path()).await;
    }
}

#[tokio::test]
async fn an_attachment_is_read_by_its_id() {
    let board = RealBoard::open().await;
    let phone = board.link.paired().await;
    let files = files(&board, &phone).await;
    let storage = AttachmentStorage::new(board.board.path().join("media"));
    let attach = |name: &str| CreateAttachment {
        issue_id: files.ticket.clone(),
        filename: name.to_owned(),
        mime_type: None,
        content: b"<p>Hi</p>".to_vec(),
    };
    for (name, kind) in [
        ("page.html", "text/html"),
        ("archive.zip", "application/octet-stream"),
    ] {
        let created = create_attachment(board.database(), &storage, attach(name)).await;
        let served = read(&phone, &format!("/attachments/{}", created.unwrap().id)).await;
        assert_eq!(served.status(), 200);
        assert_eq!(header(&served, "content-type"), kind);
        assert_eq!(
            header(&served, "content-security-policy"),
            "sandbox allow-scripts"
        );
        assert_eq!(served.text().await.unwrap(), "<p>Hi</p>");
    }
    for id in ["nothing-known", "00000000-0000-0000-0000-000000000000"] {
        assert_no_such_file(&phone, &format!("/attachments/{id}"), board.board.path()).await;
    }
}

#[tokio::test]
async fn only_a_paired_phone_reads_and_nobody_writes() {
    let board = RealBoard::open().await;
    let phone = board.link.paired().await;
    let files = files(&board, &phone).await;
    let spec = format!("/documents/{}/SPEC.md", files.spec);

    for method in [Method::POST, Method::PUT, Method::PATCH, Method::DELETE] {
        for path in [spec.as_str(), "/attachments/any"] {
            let write = phone.link.call(method.clone(), path);
            let write = write.bearer_auth(&phone.token).body("changed");
            assert_eq!(write.send().await.unwrap().status(), 405, "{method} {path}");
        }
    }
    let on_disk = std::fs::read_to_string(files.folder.join("SPEC.md"));
    assert_eq!(on_disk.unwrap(), "# Plan\n");

    let removed = (401, json!("removed"));
    let paths = [spec.as_str(), "/attachments/any"];
    for path in paths {
        let unsigned = board.link.call(Method::GET, path).send().await.unwrap();
        assert_eq!(refusal(unsigned).await, removed, "{path}");
    }
    assert_eq!(read(&phone, paths[0]).await.status(), 200);
    board.link.service.remove_device(&phone.id).unwrap();
    for path in paths {
        assert_eq!(refusal(read(&phone, path).await).await, removed, "{path}");
    }
}

async fn refusal(response: Response) -> (u16, Value) {
    let (status, body) = answer(response).await;
    (status, body["code"].clone())
}
