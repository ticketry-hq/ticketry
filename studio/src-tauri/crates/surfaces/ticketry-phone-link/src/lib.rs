#![deny(private_bounds, private_interfaces)]

//! Ticketry's phone link: the one entrance a paired phone reaches this Mac
//! through. Loopback only; the person publishes it with their own network.
//!
//! It is off until someone turns it on, and every phone holds its own
//! sign-in that can be taken away. What a phone may do is what Ticketry
//! already does: the installed GraphQL endpoint, Run item, the chat host's own
//! conversation calls, trusting a ticket's own worktree, and reading a document's
//! or attachment's file. Nothing here opens or migrates a database.

mod admission;
mod event_stream;
mod file_routes;
mod graphql_routes;
mod link_configuration;
mod paired_devices;
mod pairing_code;
mod pairing_routes;
mod refusal;
mod routes;
mod run_refusals;
mod run_routes;
mod service;
mod trust_routes;

pub use link_configuration::{PhoneLinkConfig, PhoneLinkHost, PHONE_LINK_PORT};
pub use paired_devices::PairedPhone;
pub use pairing_code::PairingCode;
pub use service::{PhoneLinkService, PhoneLinkStatus};
