//! What the app can do for its page: pair, forget, and speak to the paired Mac.

use std::path::Path;

use serde_json::Value;

use crate::graphql_stream::{FrameSink, GraphQlStreams};
use crate::link_failure::LinkFailure;
use crate::mac_client::{LinkLimits, MacClient};
use crate::mac_files::MacFile;
use crate::paired_mac::{PairedMac, PairedMacStore, PairedMacView};

pub(crate) struct PhoneSession {
    macs: PairedMacStore,
    client: MacClient,
    streams: GraphQlStreams,
}

impl PhoneSession {
    pub(crate) fn open(data_directory: &Path, limits: LinkLimits) -> Self {
        Self {
            macs: PairedMacStore::open(data_directory),
            client: MacClient::new(limits),
            streams: GraphQlStreams::default(),
        }
    }

    pub(crate) fn paired(&self) -> Option<PairedMacView> {
        self.macs.current().map(|mac| mac.view())
    }

    pub(crate) async fn pair(
        &self,
        address: &str,
        code: &str,
        device_name: &str,
    ) -> Result<PairedMacView, LinkFailure> {
        let mac = self.client.pair(address, code, device_name).await?;
        let view = mac.view();
        self.macs.save(mac)?;
        // Streams of the Mac this one replaces.
        self.streams.end_all();
        Ok(view)
    }

    pub(crate) fn forget(&self) -> Result<(), LinkFailure> {
        self.streams.end_all();
        self.macs.forget()
    }

    pub(crate) async fn execute(&self, request: String) -> Result<String, LinkFailure> {
        self.client.graphql(&self.mac()?, request).await
    }

    pub(crate) async fn call(
        &self,
        method: &str,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Value, LinkFailure> {
        self.client.call(&self.mac()?, method, path, body).await
    }

    pub(crate) async fn file(&self, path: &str) -> Result<MacFile, LinkFailure> {
        self.client.file(&self.mac()?, path).await
    }

    pub(crate) async fn subscribe(
        &self,
        subscription_id: &str,
        request: &str,
        sink: FrameSink,
    ) -> Result<String, LinkFailure> {
        self.streams
            .subscribe(&self.client, &self.mac()?, subscription_id, request, sink)
            .await
    }

    pub(crate) fn unsubscribe(&self, subscription_id: &str) -> bool {
        self.streams.unsubscribe(subscription_id)
    }

    /// A page that reloads can no longer hear its old streams.
    pub(crate) fn end_streams(&self) {
        self.streams.end_all();
    }

    fn mac(&self) -> Result<PairedMac, LinkFailure> {
        self.macs.current().ok_or_else(LinkFailure::not_paired)
    }
}
