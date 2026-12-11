use std::marker::PhantomData;
use std::time::Duration;

use futures_util::StreamExt;
use serde_json::{json, Value};
use tauri_graphql::{GraphQlSubscriptionStream, TransportApiImpl};

const STATUS: &str = r#"
subscription BoardStatus($project: String!, $after: Int) {
  run_status_stream(project_id: $project, after_cursor: $after) {
    __typename
    ... on RunStatusSnapshot { project_id cursor at runs { agent_run_id state } }
    ... on RunStatusEvent {
      project_id cursor event_id event_kind subject_kind subject_id work_item_id payload committed_at
    }
    ... on RunStatusCaughtUp { project_id cursor }
    ... on RunStatusResetRequired { project_id cursor reason }
    ... on RunStatusFailed { code message }
  }
}
"#;

/// The carrier shared by Studio's GraphQL subscription paths. Borrow the
/// transport for the lifetime of the feed so it ends before backend restart.
pub struct StatusFeed<'a> {
    stream: GraphQlSubscriptionStream,
    transport_lifetime: PhantomData<&'a TransportApiImpl>,
}

impl<'a> StatusFeed<'a> {
    pub(super) fn new(
        transport: &'a TransportApiImpl,
        project_id: &str,
        after_cursor: Option<i64>,
    ) -> Self {
        let request = json!({
            "query": STATUS,
            "variables": { "project": project_id, "after": after_cursor },
        });
        let stream = transport
            .graphql_subscription_stream(&request.to_string())
            .expect("open the public status feed");
        Self {
            stream,
            transport_lifetime: PhantomData,
        }
    }

    pub async fn next(&mut self) -> Value {
        let frame = tokio::time::timeout(Duration::from_secs(10), self.stream.next())
            .await
            .expect("the status feed emits before the deadline")
            .expect("the status feed stays open");
        let message: Value = serde_json::from_str(&frame).expect("decode the status frame");
        assert_eq!(message["type"], "next", "{message}");
        assert!(message["payload"]["errors"].is_null(), "{message}");
        message["payload"]["data"]["run_status_stream"].clone()
    }
}
