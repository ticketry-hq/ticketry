//! Length-prefixed payloads on an authenticated board stream. A payload larger
//! than one frame travels as bounded chunks, never past its caller's limit.

use std::fmt;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub(crate) const MAX_FRAME: usize = 4 * 1024 * 1024;
const MORE_CHUNKS: u32 = 1 << 31;
const MIB: usize = 1024 * 1024;

/// One sync round. `fit_batch` keeps a round within one frame, except that
/// the first change always travels whole. Board rows are text written through
/// 1 MiB GraphQL or MCP requests, and attachment bytes travel separately as
/// blobs, so one change stays far below this bound.
pub(crate) const MAX_SYNC_ROUND_BYTES: usize = 64 * MIB;

/// One join offer: the whole classified board, its retained journal (each
/// change repeats its row) and the number grant. It is the largest payload the
/// protocol sends; attachment bytes are not part of it.
pub(crate) const MAX_JOIN_OFFER_BYTES: usize = 256 * MIB;

const _: () =
    assert!(MAX_FRAME < MAX_SYNC_ROUND_BYTES && MAX_SYNC_ROUND_BYTES < MAX_JOIN_OFFER_BYTES);

/// A payload refused because it exceeds its limit, on either side.
#[derive(Debug)]
pub(crate) struct OversizedPayload {
    limit: usize,
}

impl fmt::Display for OversizedPayload {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "board payload exceeds the {} MiB limit",
            self.limit / MIB
        )
    }
}

impl std::error::Error for OversizedPayload {}

impl OversizedPayload {
    /// The refusal carried by `error`, if the payload was over its limit.
    pub(crate) fn within(error: &std::io::Error) -> Option<&Self> {
        error.get_ref()?.downcast_ref()
    }
}

fn oversized(limit: usize) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, OversizedPayload { limit })
}

/// Write `bytes` as one frame, or as chunks when `limit` exceeds one frame.
pub(crate) async fn write_payload(
    writer: &mut (impl AsyncWrite + Unpin),
    bytes: &[u8],
    limit: usize,
) -> std::io::Result<()> {
    if bytes.len() > limit {
        return Err(oversized(limit));
    }
    let mut chunks = bytes.chunks(MAX_FRAME).peekable();
    while let Some(chunk) = chunks.next() {
        let flags = if chunks.peek().is_some() {
            MORE_CHUNKS
        } else {
            0
        };
        writer.write_u32(chunk.len() as u32 | flags).await?;
        writer.write_all(chunk).await?;
    }
    writer.flush().await
}

/// Read one payload of at most `limit` bytes. Each chunk is checked against
/// the remaining allowance before anything is allocated for it.
pub(crate) async fn read_payload(
    reader: &mut (impl AsyncRead + Unpin),
    limit: usize,
) -> std::io::Result<Vec<u8>> {
    let chunkable = limit > MAX_FRAME;
    let mut received = Vec::new();
    loop {
        let header = reader.read_u32().await?;
        let size = (header & !MORE_CHUNKS) as usize;
        let more = header & MORE_CHUNKS != 0;
        if size > MAX_FRAME || size == 0 || (more && (!chunkable || size != MAX_FRAME)) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "invalid sync frame size",
            ));
        }
        if received.len() + size > limit {
            return Err(oversized(limit));
        }
        let start = received.len();
        received.resize(start + size, 0);
        reader.read_exact(&mut received[start..]).await?;
        if !more {
            return Ok(received);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_chunked_payload_within_its_limit_arrives_whole() {
        let payload = vec![7_u8; MAX_FRAME * 2 + 3];
        let (mut send, mut receive) = tokio::io::duplex(64 * 1024);
        let (_, received) = futures_util::future::try_join(
            write_payload(&mut send, &payload, MAX_FRAME * 3),
            read_payload(&mut receive, MAX_FRAME * 3),
        )
        .await
        .unwrap();
        assert_eq!(received, payload);
    }

    #[tokio::test]
    async fn the_receiver_refuses_chunks_past_its_limit_before_allocating_them() {
        // A peer that ignores the limit keeps announcing full chunks.
        let (mut send, mut receive) = tokio::io::duplex(64 * 1024);
        let flood = tokio::spawn(async move {
            for _ in 0..3 {
                send.write_u32(MAX_FRAME as u32 | MORE_CHUNKS).await?;
                send.write_all(&vec![0_u8; MAX_FRAME]).await?;
            }
            Ok::<_, std::io::Error>(())
        });
        let error = read_payload(&mut receive, MAX_FRAME * 2).await.unwrap_err();
        drop(receive);
        let _ = flood.await;
        let refusal = OversizedPayload::within(&error).expect("over-limit refusal");
        assert_eq!(refusal.to_string(), "board payload exceeds the 8 MiB limit");
    }

    #[tokio::test]
    async fn the_sender_refuses_a_payload_past_its_limit() {
        let (mut send, _receive) = tokio::io::duplex(1024);
        let error = write_payload(&mut send, &vec![0_u8; MAX_FRAME + 1], MAX_FRAME)
            .await
            .unwrap_err();
        assert!(OversizedPayload::within(&error).is_some(), "{error}");
    }

    #[tokio::test]
    async fn an_unchunked_exchange_refuses_a_continued_frame() {
        let (mut send, mut receive) = tokio::io::duplex(64 * 1024);
        let flood = tokio::spawn(async move {
            send.write_u32(MAX_FRAME as u32 | MORE_CHUNKS).await?;
            send.write_all(&vec![0_u8; MAX_FRAME]).await
        });
        let error = read_payload(&mut receive, MAX_FRAME).await.unwrap_err();
        drop(receive);
        let _ = flood.await;
        assert!(OversizedPayload::within(&error).is_none());
        assert_eq!(error.to_string(), "invalid sync frame size");
    }
}
