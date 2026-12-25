//! Every request this app makes: always to the paired Mac's phone link.

use std::time::Duration;

use reqwest::{redirect, Client, Method, RequestBuilder, Response, Url};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::git_actions::is_git_action;
use crate::link_failure::LinkFailure;
use crate::mac_address::{normalized_mac_address, PHONE_LINK_BASE_PATH};
use crate::paired_mac::PairedMac;

const PHONE_LINK_SERVICE: &str = "ticketry-phone-link";
const PROTOCOL: u64 = 3;
const PROTOCOL_HEADER: &str = "x-ticketry-phone-protocol";

#[derive(Clone, Copy)]
pub(crate) struct LinkLimits {
    pub(crate) connect: Duration,
    /// One whole ordinary call, and the wait for a stream to be accepted.
    pub(crate) call: Duration,
    /// A Git action. The Mac may take 90 seconds to have a commit message
    /// written, try a second agent for it, and give GitHub 120 seconds more.
    pub(crate) git_action: Duration,
    /// A stream that sends nothing for this long is dead. The Mac sends a
    /// keep-alive every 15 seconds.
    pub(crate) silence: Duration,
}

impl Default for LinkLimits {
    fn default() -> Self {
        Self {
            connect: Duration::from_secs(5),
            call: Duration::from_secs(30),
            git_action: Duration::from_secs(300),
            silence: Duration::from_secs(40),
        }
    }
}

pub(crate) struct MacClient {
    client: Client,
    pub(crate) limits: LinkLimits,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PairAnswer {
    token: String,
    mac_id: String,
    mac_name: String,
}

impl MacClient {
    pub(crate) fn new(limits: LinkLimits) -> Self {
        // A redirect or a proxy would carry the sign-in somewhere other than
        // the Mac the person paired with.
        let client = Client::builder()
            .connect_timeout(limits.connect)
            .redirect(redirect::Policy::none())
            .no_proxy()
            .build()
            .expect("build the phone link client");
        Self { client, limits }
    }

    /// Confirms the address is a phone link of our version before it receives
    /// the pairing code.
    pub(crate) async fn pair(
        &self,
        typed_address: &str,
        code: &str,
        device_name: &str,
    ) -> Result<PairedMac, LinkFailure> {
        let address = normalized_mac_address(typed_address)?;
        let base = format!("{address}{PHONE_LINK_BASE_PATH}");
        let hello = self.json(self.client.get(format!("{base}/hello"))).await?;
        if hello["service"] != PHONE_LINK_SERVICE {
            return Err(LinkFailure::refused(
                "not_a_phone_link",
                "Something answered at this address, but it is not Ticketry.",
            ));
        }
        if hello["protocol"] != PROTOCOL {
            return Err(LinkFailure::needs_update());
        }
        let answer = self
            .json(
                self.client
                    .post(format!("{base}/pair"))
                    .json(&json!({ "code": code, "deviceName": device_name })),
            )
            .await?;
        let answer: PairAnswer =
            serde_json::from_value(answer).map_err(|_| LinkFailure::unexpected_answer())?;
        Ok(PairedMac {
            address,
            token: answer.token,
            mac_id: answer.mac_id,
            mac_name: answer.mac_name,
        })
    }

    /// Forwards a GraphQL request and returns the answer without reading it.
    pub(crate) async fn graphql(
        &self,
        mac: &PairedMac,
        request: String,
    ) -> Result<String, LinkFailure> {
        let limit = if is_git_action(&request) {
            self.limits.git_action
        } else {
            self.limits.call
        };
        let request = self
            .signed(mac, Method::POST, "/graphql")
            .header("content-type", "application/json")
            .body(request);
        let body = self.answer(request, limit).await?;
        String::from_utf8(body).map_err(|_| LinkFailure::unexpected_answer())
    }

    /// Calls a run's or a worktree's route. The page names the path, so the
    /// finished URL is checked rather than the text: `/runs/../graphql` must
    /// not get through.
    pub(crate) async fn call(
        &self,
        mac: &PairedMac,
        method: &str,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Value, LinkFailure> {
        let allowed = Url::parse(&format!("{}{PHONE_LINK_BASE_PATH}{path}", mac.address))
            .is_ok_and(|url| is_page_route(url.path()));
        let request = match method {
            "GET" if allowed => self.signed(mac, Method::GET, path),
            "POST" if allowed => self
                .signed(mac, Method::POST, path)
                .json(body.unwrap_or(&Value::Null)),
            _ => {
                return Err(LinkFailure::refused(
                    "call_not_allowed",
                    "This app cannot make that request.",
                ))
            }
        };
        self.json(request).await
    }

    /// Opens a subscription. Only the wait for acceptance is limited here; the
    /// reader of the stream watches for silence.
    pub(crate) async fn open_stream(
        &self,
        mac: &PairedMac,
        subscription_id: &str,
        request: &str,
    ) -> Result<Response, LinkFailure> {
        let opening = self
            .signed(mac, Method::POST, "/graphql/subscribe")
            .header("accept", "text/event-stream")
            .json(&json!({ "subscriptionId": subscription_id, "request": request }))
            .header(PROTOCOL_HEADER, PROTOCOL)
            .send();
        let response = tokio::time::timeout(self.limits.call, opening)
            .await
            .map_err(|_| LinkFailure::unreachable())?
            .map_err(|_| LinkFailure::unreachable())?;
        if response.status().is_success() {
            return Ok(response);
        }
        Err(refusal(response).await)
    }

    pub(crate) fn signed(&self, mac: &PairedMac, method: Method, path: &str) -> RequestBuilder {
        self.client
            .request(
                method,
                format!("{}{PHONE_LINK_BASE_PATH}{path}", mac.address),
            )
            .bearer_auth(&mac.token)
    }

    async fn json(&self, request: RequestBuilder) -> Result<Value, LinkFailure> {
        serde_json::from_slice(&self.answer(request, self.limits.call).await?)
            .map_err(|_| LinkFailure::unexpected_answer())
    }

    async fn answer(
        &self,
        request: RequestBuilder,
        limit: Duration,
    ) -> Result<Vec<u8>, LinkFailure> {
        let body = self
            .accepted_within(request, limit)
            .await?
            .bytes()
            .await
            .map_err(|_| LinkFailure::unreachable())?;
        Ok(body.into())
    }

    /// The Mac's answer once it said yes; its body is still to be read.
    pub(crate) async fn accepted(&self, request: RequestBuilder) -> Result<Response, LinkFailure> {
        self.accepted_within(request, self.limits.call).await
    }

    async fn accepted_within(
        &self,
        request: RequestBuilder,
        limit: Duration,
    ) -> Result<Response, LinkFailure> {
        let response = request
            .header(PROTOCOL_HEADER, PROTOCOL)
            .timeout(limit)
            .send()
            .await
            .map_err(|_| LinkFailure::unreachable())?;
        if response.status().is_success() {
            Ok(response)
        } else {
            Err(refusal(response).await)
        }
    }
}

fn is_page_route(path: &str) -> bool {
    path.strip_prefix(PHONE_LINK_BASE_PATH)
        .and_then(|route| {
            route
                .strip_prefix("/runs/")
                .or_else(|| route.strip_prefix("/worktrees/"))
        })
        .is_some_and(|rest| !rest.is_empty())
}

async fn refusal(response: Response) -> LinkFailure {
    let status = response.status();
    let body = response.bytes().await.unwrap_or_default();
    LinkFailure::from_answer(status, &body)
}
