//! The open GraphQL subscriptions, and the one promise each makes to the page:
//! exactly one `complete` frame, however the stream ends.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use reqwest::Response;
use serde_json::Value;
use tokio::sync::oneshot;

use crate::event_stream::EventStreamParser;
use crate::link_failure::LinkFailure;
use crate::mac_client::MacClient;
use crate::paired_mac::PairedMac;

const ACCEPTED_FRAME: &str = r#"{"type":"accepted"}"#;
const COMPLETE_FRAME: &str = r#"{"type":"complete"}"#;

/// Delivers one frame to the page. A Tauri channel in the app.
pub(crate) type FrameSink = Box<dyn Fn(String) + Send + Sync>;

/// Dropping an entry ends its stream.
#[derive(Default)]
struct OpenStreams {
    opened: u64,
    by_id: HashMap<String, (u64, oneshot::Sender<()>)>,
}

#[derive(Clone, Default)]
pub(crate) struct GraphQlStreams(Arc<Mutex<OpenStreams>>);

/// One stream's place in the registry, given back when it ends.
struct StreamPlace {
    streams: GraphQlStreams,
    id: String,
    opened: u64,
    ended: oneshot::Receiver<()>,
}

impl GraphQlStreams {
    pub(crate) async fn subscribe(
        &self,
        client: &MacClient,
        mac: &PairedMac,
        subscription_id: &str,
        request: &str,
        sink: FrameSink,
    ) -> Result<String, LinkFailure> {
        // Taken before the request, so an unsubscribe while the Mac is still
        // answering finds the stream.
        let mut place = self.take_place(subscription_id)?;
        let response = tokio::select! {
            biased;
            _ = &mut place.ended => None,
            opened = client.open_stream(mac, subscription_id, request) => Some(opened?),
        };
        match response {
            Some(response) => {
                tokio::spawn(relay(place, response, client.limits.silence, sink));
            }
            None => sink(COMPLETE_FRAME.to_owned()),
        }
        Ok(ACCEPTED_FRAME.to_owned())
    }

    pub(crate) fn unsubscribe(&self, subscription_id: &str) -> bool {
        self.lock().by_id.remove(subscription_id).is_some()
    }

    pub(crate) fn end_all(&self) {
        self.lock().by_id.clear();
    }

    fn take_place(&self, subscription_id: &str) -> Result<StreamPlace, LinkFailure> {
        let mut streams = self.lock();
        if streams.by_id.contains_key(subscription_id) {
            return Err(LinkFailure::refused(
                "subscription_active",
                "This subscription is already open.",
            ));
        }
        let (end, ended) = oneshot::channel();
        streams.opened += 1;
        let opened = streams.opened;
        streams
            .by_id
            .insert(subscription_id.to_owned(), (opened, end));
        Ok(StreamPlace {
            streams: self.clone(),
            id: subscription_id.to_owned(),
            opened,
            ended,
        })
    }

    fn lock(&self) -> MutexGuard<'_, OpenStreams> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl Drop for StreamPlace {
    fn drop(&mut self) {
        let mut streams = self.streams.lock();
        // After an unsubscribe the page may already have reused the id.
        if streams
            .by_id
            .get(&self.id)
            .is_some_and(|(opened, _)| *opened == self.opened)
        {
            streams.by_id.remove(&self.id);
        }
    }
}

async fn relay(
    mut place: StreamPlace,
    mut response: Response,
    silence: std::time::Duration,
    sink: FrameSink,
) {
    let mut parser = EventStreamParser::default();
    'open: loop {
        let chunk = tokio::select! {
            biased;
            _ = &mut place.ended => break,
            chunk = tokio::time::timeout(silence, response.chunk()) => chunk,
        };
        let Ok(Ok(Some(chunk))) = chunk else { break };
        for frame in parser.push(&chunk) {
            // The Mac may announce the end itself; the page hears it once.
            if is_complete(&frame) {
                break 'open;
            }
            sink(frame);
        }
    }
    // The id is free again by the time the page hears that the stream ended.
    drop(place);
    sink(COMPLETE_FRAME.to_owned());
}

fn is_complete(frame: &str) -> bool {
    serde_json::from_str::<Value>(frame).is_ok_and(|frame| frame["type"] == "complete")
}
