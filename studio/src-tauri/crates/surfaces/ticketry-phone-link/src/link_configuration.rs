//! What the owning process gives the phone link when it starts it.

use std::path::PathBuf;

use sea_orm::DatabaseConnection;
use tauri_graphql::TransportApiImpl;
use ticketry_documents::DocumentsService;
use ticketry_terminal::{TerminalCleanupService, TerminalLaunchService};
use ticketry_work_management::AttachmentStorage;

/// The fixed loopback port a phone's address names.
pub const PHONE_LINK_PORT: u16 = 45210;

/// Who this Mac is and where the link keeps its phones.
#[derive(Clone, Debug)]
pub struct PhoneLinkConfig {
    /// Holds `phone-link.json`.
    pub data_directory: PathBuf,
    /// Port zero asks the OS for a free one.
    pub port: u16,
    pub mac_name: String,
    pub app_version: String,
    pub edition: String,
    /// Development only: a code that always pairs and never expires.
    pub fixed_code: Option<String>,
}

/// The running Ticketry the link serves.
#[derive(Clone)]
pub struct PhoneLinkHost {
    pub api: TransportApiImpl,
    pub database: DatabaseConnection,
    /// Must hold the runtime's chat host slot: runs, replies and answers all
    /// reach the chat host through it.
    pub terminal_launch: TerminalLaunchService,
    pub cleanup: TerminalCleanupService,
    pub documents: DocumentsService,
    pub attachments: AttachmentStorage,
}
