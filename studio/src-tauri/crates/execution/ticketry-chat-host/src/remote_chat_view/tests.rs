use std::{
    io::{Read, Write},
    net::TcpListener,
    thread,
};

use serde_json::json;

use super::*;

fn descriptor(environment: &str, protocol: u32) -> String {
    let json = json!({
        "environmentId": environment,
        "serverVersion": "0.1.15",
        "orchestrationProtocolVersion": protocol,
        "databaseMigration": T3_PIN.migration + 1,
    });
    format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{json}",
        json.to_string().len()
    )
}

fn scratch_server(responses: Vec<String>) -> (String, thread::JoinHandle<()>) {
    let socket = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", socket.local_addr().unwrap());
    let server = thread::spawn(move || {
        for response in responses {
            let (mut stream, _) = socket.accept().unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(3)))
                .unwrap();
            let mut request = Vec::new();
            let mut bytes = [0; 1024];
            while !request.ends_with(b"\r\n\r\n") {
                let count = stream.read(&mut bytes).unwrap();
                assert_ne!(count, 0);
                request.extend_from_slice(&bytes[..count]);
            }
            let request = String::from_utf8(request).unwrap().to_ascii_lowercase();
            assert!(request.starts_with("get /.well-known/t3/environment http/"));
            assert!(!request.contains("authorization:"));
            assert!(!request.contains("cookie:"));
            stream.write_all(response.as_bytes()).unwrap();
        }
    });
    (origin, server)
}

#[tokio::test]
async fn verifies_the_environment_and_accepts_an_updated_server_when_its_protocol_matches() {
    let (wrong, wrong_server) = scratch_server(vec![descriptor("other-device", T3_PIN.protocol)]);
    assert_eq!(
        preflight_remote_chat_view(&wrong, "mini", "thread-1").await,
        Err(RemoteChatViewRefusal::WrongEnvironment),
    );

    let (right, right_server) = scratch_server(vec![
        descriptor("mini", T3_PIN.protocol + 1),
        descriptor("mini", T3_PIN.protocol),
    ]);
    let thread_url = format!("{right}/mini/thread-1");
    assert_eq!(
        preflight_remote_chat_view(&right, "mini", "thread-1")
            .await
            .unwrap(),
        RemoteChatViewPreflight::VersionMismatch {
            thread_url: thread_url.clone()
        },
    );
    assert_eq!(
        preflight_remote_chat_view(&right, "mini", "thread-1")
            .await
            .unwrap(),
        RemoteChatViewPreflight::Compatible {
            origin: right,
            thread_url
        },
    );
    wrong_server.join().unwrap();
    right_server.join().unwrap();
}

#[tokio::test]
async fn t3_launch_and_delegated_thread_ids_keep_their_identity_in_the_url() {
    let launch_id = format!("mcp:launch:{}", "a".repeat(64));
    let delegated_suffix = format!(
        "command%3Amcp%3A{}%3Adelegate-task%3Arelease-notes-{}",
        "a".repeat(36),
        "b".repeat(40),
    );
    let delegated_id = format!("thread:delegated-task:{delegated_suffix}");
    let encoded_delegated_id = format!(
        "thread:delegated-task:{}",
        delegated_suffix.replace('%', "%25")
    );
    let (origin, server) = scratch_server(vec![
        descriptor("mini", T3_PIN.protocol),
        descriptor("mini", T3_PIN.protocol + 1),
    ]);
    assert_eq!(
        preflight_remote_chat_view(&origin, "mini", &launch_id).await,
        Ok(RemoteChatViewPreflight::Compatible {
            origin: origin.clone(),
            thread_url: format!("{origin}/mini/{launch_id}"),
        }),
    );
    assert_eq!(
        preflight_remote_chat_view(&origin, "mini", &delegated_id).await,
        Ok(RemoteChatViewPreflight::VersionMismatch {
            thread_url: format!("{origin}/mini/{encoded_delegated_id}"),
        }),
    );
    server.join().unwrap();
}

#[tokio::test]
async fn refuses_addresses_carrying_credentials_and_never_follows_redirects() {
    // The unauthenticated redirect is not part of the address the local T3
    // gave this caller. It cannot establish this remote route.
    let (redirect, server) = scratch_server(vec![
        "HTTP/1.1 302 Found\r\nLocation: /unexpected\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(),
    ]);
    assert_eq!(
        preflight_remote_chat_view(&redirect, "mini", "thread-1").await,
        Err(RemoteChatViewRefusal::Unreachable),
    );
    server.join().unwrap();
    assert_eq!(
        preflight_remote_chat_view("https://t3.example/?code=secret", "mini", "thread-1").await,
        Err(RemoteChatViewRefusal::UnusableLinkAddress),
    );
    let oversized = "x".repeat(MAX_THREAD_ID_BYTES + 1);
    for thread_id in [
        "../elsewhere",
        "..",
        "thread#fragment",
        "thread\n",
        &oversized,
    ] {
        assert_eq!(
            preflight_remote_chat_view("https://t3.example/", "mini", thread_id).await,
            Err(RemoteChatViewRefusal::InvalidThread),
        );
    }
    assert_eq!(
        preflight_remote_chat_view("https://t3.example/", "mini:other", "thread-1").await,
        Err(RemoteChatViewRefusal::InvalidThread),
    );
}
