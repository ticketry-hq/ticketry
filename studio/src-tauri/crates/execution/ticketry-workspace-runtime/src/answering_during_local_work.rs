//! Keep a Board link answering while this Mac is busy with local work.
//!
//! The peer closes a link that sends nothing for 45 seconds. Looking at every
//! ticket's files can take longer than that on a loaded Mac, or wait behind
//! another pass, so exchanges go on beside work that does not finish soon.
//! The work re-reads each row under the writer before recording a local
//! edit, so a peer's change arriving meanwhile is never published as one.

use std::{future::Future, time::Duration};

use tokio::{sync::Notify, time::timeout};

/// Work shorter than this finishes before the next exchange, as usual.
const ANSWER_INTERVAL: Duration = Duration::from_secs(10);

/// Finish `work`, running `exchange` whenever another interval passes first.
/// An exchange that has started always completes, so the stream stays framed.
pub(crate) async fn answer_during<E, F>(
    work: impl Future<Output = Result<(), E>>,
    exchange: &impl Fn() -> F,
) -> Result<(), E>
where
    F: Future<Output = Result<(), E>>,
{
    let finished = Notify::new();
    let work = async {
        work.await?;
        finished.notify_one();
        Ok(())
    };
    let answers = async {
        while timeout(ANSWER_INTERVAL, finished.notified()).await.is_err() {
            exchange().await?;
        }
        Ok(())
    };
    tokio::try_join!(work, answers).map(|_| ())
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use tokio::time::{sleep, Instant};

    use super::*;

    async fn exchanges_during(work: Duration, each: Duration) -> (usize, Duration) {
        let exchanges = Cell::new(0);
        let started = Instant::now();
        answer_during::<(), _>(
            async {
                sleep(work).await;
                Ok(())
            },
            &|| async {
                sleep(each).await;
                exchanges.set(exchanges.get() + 1);
                Ok(())
            },
        )
        .await
        .unwrap();
        (exchanges.get(), started.elapsed())
    }

    #[tokio::test(start_paused = true)]
    async fn short_work_is_not_interrupted_and_long_work_never_goes_silent() {
        let second = Duration::from_secs(1);
        assert_eq!(exchanges_during(second * 4, second).await, (0, second * 4));
        assert_eq!(
            exchanges_during(second * 119, second).await,
            (10, second * 119)
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_started_exchange_completes_after_the_work_does() {
        let second = Duration::from_secs(1);
        assert_eq!(
            exchanges_during(second * 11, second * 5).await,
            (1, second * 15)
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_failed_exchange_ends_the_link_at_once() {
        let started = Instant::now();
        let ended = answer_during(std::future::pending(), &|| async { Err("closed") }).await;
        assert_eq!(ended, Err("closed"));
        assert_eq!(started.elapsed(), ANSWER_INTERVAL);
    }
}
