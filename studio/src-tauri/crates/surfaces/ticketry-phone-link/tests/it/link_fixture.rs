//! A phone link on a free port over a tiny GraphQL schema, and a phone that
//! calls it.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use async_graphql::dynamic::{
    Field, FieldFuture, FieldValue, Object, Schema, Subscription, SubscriptionField,
    SubscriptionFieldFuture, TypeRef,
};
use async_trait::async_trait;
use futures_util::{stream, StreamExt};
use reqwest::{Client, Method, RequestBuilder, Response};
use serde_json::{json, Value};
use tauri_graphql::{GraphQlEndpoint, TransportApiImpl};
use ticketry_documents::DocumentsService;
use ticketry_launch::{ChatHostSlot, TerminalLaunchError};
use ticketry_phone_link::{PhoneLinkConfig, PhoneLinkHost, PhoneLinkService};
use ticketry_terminal::{
    TerminalCleanupService, TerminalLaunchCheckpoint, TerminalLaunchRuntime, TerminalLaunchService,
    TerminalRuntimeObservation,
};
use ticketry_work_management::AttachmentStorage;

use super::chat_fake::FakeChat;

/// Nothing here may open a terminal.
struct NoTerminal;

#[async_trait]
impl TerminalLaunchRuntime for NoTerminal {
    async fn observe(&self, _: &str) -> TerminalRuntimeObservation {
        TerminalRuntimeObservation::Missing
    }

    async fn materialize_and_create(
        &self,
        _: &ticketry_entities::launch_material::Model,
        _: &dyn TerminalLaunchCheckpoint,
    ) -> Result<(), TerminalLaunchError> {
        panic!("the phone link starts chats only")
    }
}

/// How many `slowWrite`s ran to their end.
pub static SLOW_WRITES: AtomicUsize = AtomicUsize::new(0);

/// `{ ready }`, a write that takes a while, a subscription that finishes and
/// one that never does.
fn tiny_api() -> TransportApiImpl {
    let query = Object::new("Query").field(Field::new(
        "ready",
        TypeRef::named_nn(TypeRef::BOOLEAN),
        |_| FieldFuture::new(async { Ok(Some(FieldValue::value(true))) }),
    ));
    let mutation = Object::new("Mutation").field(Field::new(
        "slowWrite",
        TypeRef::named_nn(TypeRef::BOOLEAN),
        |_| {
            FieldFuture::new(async {
                tokio::time::sleep(Duration::from_millis(400)).await;
                SLOW_WRITES.fetch_add(1, Ordering::SeqCst);
                Ok(Some(FieldValue::value(true)))
            })
        },
    ));
    let ticks = |name: &'static str, endless: bool| {
        SubscriptionField::new(name, TypeRef::named_nn(TypeRef::INT), move |_| {
            SubscriptionFieldFuture::new(async move {
                let ticks = stream::iter([1, 2]);
                let ticks = if endless {
                    ticks.chain(stream::pending()).boxed()
                } else {
                    ticks.boxed()
                };
                Ok(ticks.map(|tick| Ok(FieldValue::value(tick))))
            })
        })
    };
    let subscription = Subscription::new("Subscription")
        .field(ticks("twice", false))
        .field(ticks("endless", true));
    let api = TransportApiImpl::new();
    api.install_endpoint(GraphQlEndpoint::new(
        Schema::build("Query", Some("Mutation"), Some("Subscription"))
            .register(query)
            .register(mutation)
            .register(subscription)
            .finish()
            .unwrap(),
    ))
    .unwrap();
    api
}

pub fn config(data_directory: &Path, port: u16) -> PhoneLinkConfig {
    PhoneLinkConfig {
        data_directory: data_directory.to_owned(),
        port,
        mac_name: "Test Mac".to_owned(),
        app_version: "1.2.3".to_owned(),
        edition: "pocock".to_owned(),
        fixed_code: None,
    }
}

/// The tiny Ticketry, with `slot` as its chat host.
pub async fn tiny_host(slot: ChatHostSlot) -> PhoneLinkHost {
    let database = sea_orm::Database::connect("sqlite::memory:").await.unwrap();
    PhoneLinkHost {
        api: tiny_api(),
        terminal_launch: TerminalLaunchService::new(database.clone(), Arc::new(NoTerminal))
            .with_chat_host(slot),
        cleanup: TerminalCleanupService::with_tmux(database.clone()),
        documents: DocumentsService::new(database.clone()),
        // Never read: no test over this host has an attachment.
        attachments: AttachmentStorage::new(std::env::temp_dir().join("no-attachments")),
        database,
    }
}

pub struct Link {
    pub service: PhoneLinkService,
    pub chat: Arc<FakeChat>,
    _directory: tempfile::TempDir,
    client: Client,
}

impl Link {
    /// Turned on, listening, with a chat host.
    pub async fn on() -> Self {
        let chat = Arc::new(FakeChat::default());
        let slot = ChatHostSlot::new();
        slot.install(chat.clone());
        Self::with(tiny_host(slot).await, chat).await
    }

    pub async fn with(host: PhoneLinkHost, chat: Arc<FakeChat>) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let service = PhoneLinkService::start(config(directory.path(), 0), host).await;
        let status = service.set_enabled(true).await.unwrap();
        assert!(status.listening, "{status:?}");
        Self {
            service,
            chat,
            _directory: directory,
            client: Client::new(),
        }
    }

    /// A call with no protocol and no sign-in.
    pub fn bare(&self, method: Method, path: &str) -> RequestBuilder {
        let address = self.service.status().address;
        self.client
            .request(method, format!("{address}/phone-link{path}"))
            .timeout(Duration::from_secs(10))
    }

    pub fn call(&self, method: Method, path: &str) -> RequestBuilder {
        self.bare(method, path)
            .header("x-ticketry-phone-protocol", "3")
    }

    pub async fn try_code(&self, code: &str) -> Response {
        self.call(Method::POST, "/pair")
            .json(&json!({ "code": code, "deviceName": "Test phone" }))
            .send()
            .await
            .unwrap()
    }

    pub async fn paired(&self) -> Phone<'_> {
        let code = self.service.create_code().unwrap().code;
        let response = self.try_code(&code).await;
        assert_eq!(response.status(), 200);
        let answer: Value = response.json().await.unwrap();
        Phone {
            link: self,
            token: answer["token"].as_str().unwrap().to_owned(),
            id: answer["deviceId"].as_str().unwrap().to_owned(),
        }
    }
}

pub struct Phone<'a> {
    pub link: &'a Link,
    pub token: String,
    pub id: String,
}

impl Phone<'_> {
    pub async fn get(&self, path: &str) -> (u16, Value) {
        let request = self.link.call(Method::GET, path).bearer_auth(&self.token);
        answer(request.send().await.unwrap()).await
    }

    pub async fn post(&self, path: &str, body: Value) -> (u16, Value) {
        answer(self.open(path, body).await).await
    }

    pub async fn graphql(&self, query: &str, variables: Value) -> Value {
        let (status, body) = self
            .post(
                "/graphql",
                json!({ "query": query, "variables": variables }),
            )
            .await;
        assert_eq!(status, 200);
        body
    }

    /// Opens `subscription { <field> }`.
    pub async fn subscribe(&self, field: &str) -> Response {
        let request = json!({ "query": format!("subscription {{ {field} }}") }).to_string();
        self.open(
            "/graphql/subscribe",
            json!({ "subscriptionId": "sub-1", "request": request }),
        )
        .await
    }

    async fn open(&self, path: &str, body: Value) -> Response {
        self.link
            .call(Method::POST, path)
            .bearer_auth(&self.token)
            .json(&body)
            .send()
            .await
            .unwrap()
    }
}

pub async fn answer(response: Response) -> (u16, Value) {
    let status = response.status().as_u16();
    (status, response.json().await.unwrap())
}

/// Reads until `text` has arrived, so a stream is known to be open.
pub async fn read_until(stream: &mut Response, text: &str) -> String {
    let mut read = String::new();
    while !read.contains(text) {
        let chunk = tokio::time::timeout(Duration::from_secs(5), stream.chunk())
            .await
            .expect("the stream said nothing")
            .unwrap()
            .expect("the stream ended early");
        read.push_str(std::str::from_utf8(&chunk).unwrap());
    }
    read
}

/// Asserts the stream ends now, well before any keep-alive.
pub async fn assert_ends(stream: &mut Response) {
    let end = tokio::time::timeout(Duration::from_secs(2), stream.chunk())
        .await
        .expect("the stream stayed open");
    assert!(matches!(end, Ok(None)), "ended cleanly: {end:?}");
}
