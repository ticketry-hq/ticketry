//! Transfer only requested content referenced by this board's attachment rows.

use std::collections::BTreeSet;
use std::io;

use sea_orm::{
    ColumnTrait, DatabaseConnection, DbErr, EntityTrait, QueryFilter, QuerySelect, TransactionTrait,
};
use ticketry_entities::{attachment, BoardDesignFileColumn, BoardDesignFileEntity};
use ticketry_runs::StatusEventRepository;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::blob_store::{valid_digest, BoardBlobStore, MAX_BOARD_FILE_BYTES};

const DIGEST_BYTES: usize = 64;
const TRANSFER_CHUNK: usize = 64 * 1024;

pub(crate) async fn exchange<S>(
    database: &DatabaseConnection,
    events: &StatusEventRepository,
    store: &BoardBlobStore,
    connection: &mut S,
) -> Result<(), DbErr>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    // One read finds both what to request and which tickets to announce once
    // their content arrives.
    let attachments = attachment::Entity::find()
        .select_only()
        .column(attachment::Column::ContentDigest)
        .column(attachment::Column::IssueId)
        .filter(attachment::Column::ContentDigest.is_not_null())
        .distinct()
        .into_tuple::<(String, String)>()
        .all(database)
        .await?
        .into_iter()
        .filter(|(digest, _)| valid_digest(digest))
        .collect::<BTreeSet<_>>();
    let mut references = attachments
        .iter()
        .map(|(digest, _)| digest.clone())
        .collect::<BTreeSet<_>>();
    references.extend(
        BoardDesignFileEntity::find()
            .select_only()
            .column(BoardDesignFileColumn::ContentDigest)
            .filter(BoardDesignFileColumn::ContentDigest.is_not_null())
            .distinct()
            .into_tuple::<String>()
            .all(database)
            .await?
            .into_iter()
            .filter(|digest| valid_digest(digest)),
    );
    let (references, missing) = {
        let store = store.clone();
        tokio::task::spawn_blocking(move || {
            let missing = references
                .iter()
                .filter(|digest| store.open_verified(digest).is_err())
                .cloned()
                .collect::<BTreeSet<_>>();
            (references, missing)
        })
        .await
        .map_err(io::Error::other)
        .map_err(wire)?
    };
    let (mut read, mut write) = tokio::io::split(connection);
    let send_requests = async {
        for digest in &missing {
            write.write_u8(Frame::Request as u8).await?;
            write.write_all(digest.as_bytes()).await?;
        }
        write.write_u8(Frame::RequestsFinished as u8).await?;
        write.flush().await
    };
    let receive_requests = async {
        let mut requested = BTreeSet::new();
        let mut previous = String::new();
        loop {
            match Frame::read(&mut read).await? {
                Frame::Request => {
                    let digest = read_digest(&mut read).await?;
                    if digest <= previous {
                        return Err(invalid());
                    }
                    if references.contains(&digest) {
                        requested.insert(digest.clone());
                    }
                    previous = digest;
                }
                Frame::RequestsFinished => return Ok(requested),
                _ => return Err(invalid()),
            }
        }
    };
    let (_, requests) = futures_util::future::try_join(send_requests, receive_requests)
        .await
        .map_err(wire)?;
    let transmit = async {
        for digest in requests {
            send_blob(store, &digest, &mut write).await?;
        }
        write.write_u8(Frame::ResponsesFinished as u8).await?;
        write.flush().await
    };
    let receive = async {
        let mut missing = missing;
        let mut installed = Vec::new();
        loop {
            match Frame::read(&mut read).await? {
                Frame::Blob => {
                    let digest = read_digest(&mut read).await?;
                    let length = read.read_u64().await?;
                    if !missing.remove(&digest) || length > MAX_BOARD_FILE_BYTES {
                        return Err(invalid());
                    }
                    let mut bytes = vec![0; length as usize];
                    read.read_exact(&mut bytes).await?;
                    let install_digest = digest.clone();
                    let store = store.clone();
                    tokio::task::spawn_blocking(move || {
                        store.receive(&install_digest, length, bytes.as_slice())
                    })
                    .await
                    .map_err(io::Error::other)??;
                    installed.push(digest);
                }
                Frame::ResponsesFinished => return Ok(installed),
                _ => return Err(invalid()),
            }
        }
    };
    let (_, installed) = futures_util::future::try_join(transmit, receive)
        .await
        .map_err(wire)?;
    let installed = installed.into_iter().collect::<BTreeSet<_>>();
    let tickets = attachments
        .iter()
        .filter(|(digest, _)| installed.contains(digest))
        .map(|(_, ticket)| ticket.as_str())
        .collect::<BTreeSet<_>>();
    if !tickets.is_empty() {
        let transaction = database.begin().await?;
        for ticket in tickets {
            crate::apply_attachments::publish(&transaction, events, ticket).await?;
        }
        transaction.commit().await?;
        events.wake_committed();
    }
    Ok(())
}

#[repr(u8)]
enum Frame {
    Request = 1,
    RequestsFinished = 2,
    Blob = 3,
    ResponsesFinished = 4,
}

impl Frame {
    async fn read(input: &mut (impl AsyncRead + Unpin)) -> io::Result<Self> {
        match input.read_u8().await? {
            1 => Ok(Self::Request),
            2 => Ok(Self::RequestsFinished),
            3 => Ok(Self::Blob),
            4 => Ok(Self::ResponsesFinished),
            _ => Err(invalid()),
        }
    }
}

async fn read_digest(input: &mut (impl AsyncRead + Unpin)) -> io::Result<String> {
    let mut bytes = [0; DIGEST_BYTES];
    input.read_exact(&mut bytes).await?;
    let digest = String::from_utf8(bytes.to_vec()).map_err(|_| invalid())?;
    if !valid_digest(&digest) {
        return Err(invalid());
    }
    Ok(digest)
}

async fn send_blob(
    store: &BoardBlobStore,
    digest: &str,
    output: &mut (impl AsyncWrite + Unpin),
) -> io::Result<()> {
    let file = {
        let store = store.clone();
        let digest = digest.to_owned();
        tokio::task::spawn_blocking(move || store.open_verified(&digest))
            .await
            .map_err(io::Error::other)?
    };
    let Ok(file) = file else {
        return Ok(());
    };
    let length = file.metadata()?.len();
    output.write_u8(Frame::Blob as u8).await?;
    output.write_all(digest.as_bytes()).await?;
    output.write_u64(length).await?;
    let mut source = tokio::fs::File::from_std(file).take(length);
    let mut buffer = vec![0; TRANSFER_CHUNK];
    let mut sent = 0;
    loop {
        let read = source.read(&mut buffer).await?;
        if read == 0 {
            break;
        }
        output.write_all(&buffer[..read]).await?;
        sent += read as u64;
    }
    if sent != length {
        return Err(invalid());
    }
    Ok(())
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Invalid board file exchange")
}

fn wire(error: io::Error) -> DbErr {
    DbErr::Custom(error.to_string())
}
