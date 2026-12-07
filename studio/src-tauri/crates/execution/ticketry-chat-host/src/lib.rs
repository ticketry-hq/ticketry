#![deny(private_bounds, private_interfaces)]

//! What Ticketry knows about a T3 Code chat host.
//!
//! Phase 1 of the T3 chat host plan (`docs/plans/2026-12-07-t3-chat-host-plan.md`)
//! reads a hand-made development file instead of supervising a sidecar: where the
//! sidecar listens, which thread belongs to which agent run, and how to mint a
//! one-time sign-in token. It also reads a thread's standing from the sidecar and
//! decides what a chat tab shows from one route-guard sample. Phase 2 adds sidecar
//! supervision and launch to this crate.
//!
//! Nothing here ever logs or returns a bearer token or a pairing credential except
//! [`PairingToken::expose_for_url_fragment`], whose caller puts it straight into a
//! navigation.

mod dev_endpoint;
mod pairing;
mod route_verdict;
mod thread_snapshot;

pub use dev_endpoint::{DevEndpoint, DevEndpointError, PublicChatEndpoint, DEV_ENDPOINT_VARIABLE};
pub use pairing::{mint_pairing_token, PairingError, PairingToken};
pub use route_verdict::{route_verdict, RouteReport, RouteVerdict};
pub use thread_snapshot::{fetch_thread_standing, ThreadStanding};
