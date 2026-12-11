use sea_orm::{ActiveModelTrait, ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, Set};
use std::fmt::Write;
use ticketry_board_sync::MAX_BOARD_FILE_BYTES;
use ticketry_entities::{attachment, issue};

use super::{begin_write, database_uuid, AttachmentStorage, CommandError};

pub struct AttachmentContent {
    pub filename: String,
    pub bytes: Vec<u8>,
}

impl AttachmentContent {
    pub fn content_disposition(&self) -> String {
        let mut value = String::from("attachment; filename*=UTF-8''");
        for byte in self.filename.bytes() {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_') {
                value.push(char::from(byte));
            } else {
                write!(value, "%{byte:02X}").expect("writing to a String cannot fail");
            }
        }
        value
    }
}

/// Backfill existing attachments from their registered local file before a
/// board is shared. Files already indexed are skipped. A file over the limit
/// stays on this Mac and, once the board is shared, gets its history line.
/// An unreadable file is retried on a later startup.
pub async fn prepare_existing(
    database: &DatabaseConnection,
    storage: &AttachmentStorage,
) -> Result<(), CommandError> {
    let legacy = attachment::Entity::find()
        .filter(attachment::Column::ContentDigest.is_null())
        .all(database)
        .await?;
    for row in legacy {
        let known_size = row.size.and_then(|size| u64::try_from(size).ok());
        if let Some(size) = known_size.filter(|size| *size > MAX_BOARD_FILE_BYTES) {
            record_oversized(database, &row, size).await?;
            continue;
        }
        let Some(body) = storage.read_local_file(&row.file) else {
            continue;
        };
        if body.len() as u64 > MAX_BOARD_FILE_BYTES {
            record_oversized(database, &row, body.len() as u64).await?;
            continue;
        }
        let transaction = begin_write(database).await?;
        let current = attachment::Entity::find_by_id(row.id.clone())
            .filter(attachment::Column::ContentDigest.is_null())
            .one(&transaction)
            .await?;
        let Some(current) = current.filter(|current| current.file == row.file) else {
            continue;
        };
        let Ok(digest) = storage.blobs.store(&body) else {
            // The original registered file remains readable and can be
            // indexed on a later startup when the store is writable.
            continue;
        };
        let mut model: attachment::ActiveModel = current.into();
        model.content_digest = Set(Some(digest));
        model.size = Set(Some(body.len() as i32));
        model.update(&transaction).await?;
        transaction.commit().await?;
    }
    Ok(())
}

async fn record_oversized(
    database: &DatabaseConnection,
    row: &attachment::Model,
    size: u64,
) -> Result<(), CommandError> {
    let transaction = begin_write(database).await?;
    let Some(ticket) = issue::Entity::find_by_id(&row.issue_id)
        .one(&transaction)
        .await?
    else {
        return Ok(());
    };
    if super::oversized::record(&transaction, row, &ticket.project_id, size).await? {
        transaction.commit().await?;
    }
    Ok(())
}

/// Resolve bytes by the registered attachment identity. Registered legacy
/// files and digest-backed replicas use the same caller-facing read.
pub async fn read_content(
    database: &DatabaseConnection,
    storage: &AttachmentStorage,
    id: &str,
) -> Result<Option<AttachmentContent>, CommandError> {
    let Some(row) = attachment::Entity::find_by_id(database_uuid(id, "id")?)
        .one(database)
        .await?
    else {
        return Ok(None);
    };
    let body = match &row.content_digest {
        Some(digest) => storage.blobs.read(digest).ok(),
        None => storage.read_local_file(&row.file),
    };
    Ok(body.map(|bytes| AttachmentContent {
        filename: row.filename,
        bytes,
    }))
}
