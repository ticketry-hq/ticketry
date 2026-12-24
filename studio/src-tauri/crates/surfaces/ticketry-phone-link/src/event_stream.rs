//! Server-sent events that say they are alive and end when told to.

use std::{convert::Infallible, future::Future, time::Duration};

use futures_util::{stream, Stream, StreamExt};

/// How long a stream may be silent before it says it is still there.
pub(crate) const KEEP_ALIVE: Duration = Duration::from_secs(15);

/// Frames `frames` as events with a comment in every silence of
/// [`KEEP_ALIVE`]. It ends when `frames` does or as soon as `ended` resolves.
pub(crate) fn event_stream(
    frames: impl Stream<Item = String> + Send + Unpin + 'static,
    ended: impl Future<Output = ()> + Send + 'static,
) -> impl Stream<Item = Result<String, Infallible>> + Send {
    stream::unfold(frames, |mut frames| async move {
        let event = tokio::select! {
            frame = frames.next() => format!("data: {}\n\n", frame?),
            () = tokio::time::sleep(KEEP_ALIVE) => ": keep-alive\n\n".to_owned(),
        };
        Some((Ok(event), frames))
    })
    .take_until(ended)
}

#[cfg(test)]
mod tests {
    use tokio::time::Instant;
    use tokio_util::sync::CancellationToken;

    use super::*;

    #[tokio::test]
    async fn a_silent_stream_says_it_is_alive_every_fifteen_seconds() {
        tokio::time::pause();
        let started = Instant::now();
        let mut events = Box::pin(event_stream(
            stream::pending::<String>(),
            std::future::pending(),
        ));
        for beat in 1..=3 {
            let event = events.next().await.unwrap().unwrap();
            assert_eq!(event, ": keep-alive\n\n");
            // A timer rounds up to its next millisecond.
            assert_eq!(started.elapsed().as_secs(), 15 * beat);
        }
    }

    #[tokio::test]
    async fn it_ends_with_its_frames_or_at_once_when_told() {
        let frames = stream::iter(["one".to_owned(), "two".to_owned()]);
        let events: Vec<_> = event_stream(frames, std::future::pending())
            .map(Result::unwrap)
            .collect()
            .await;
        assert_eq!(events, ["data: one\n\n", "data: two\n\n"]);

        let ended = CancellationToken::new();
        let events = event_stream(stream::pending::<String>(), ended.clone().cancelled_owned());
        ended.cancel();
        assert_eq!(events.count().await, 0);
    }
}
