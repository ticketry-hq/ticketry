//! Detect a stalled Board link without timing out a large transfer that is
//! still making progress. Each I/O direction gets its own idle deadline.

use std::{
    future::Future,
    io,
    pin::Pin,
    task::{Context, Poll},
    time::Duration,
};

use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    time::{self, Sleep},
};

const IDLE_IO: Duration = Duration::from_secs(45);

pub(super) struct BoardIoDeadline<S> {
    stream: S,
    read: Option<Pin<Box<Sleep>>>,
    write: Option<Pin<Box<Sleep>>>,
}

impl<S> BoardIoDeadline<S> {
    pub(super) fn new(stream: S) -> Self {
        Self {
            stream,
            read: None,
            write: None,
        }
    }
}

fn with_deadline<T>(
    progress: Poll<io::Result<T>>,
    timer: &mut Option<Pin<Box<Sleep>>>,
    cx: &mut Context<'_>,
) -> Poll<io::Result<T>> {
    if progress.is_ready() {
        *timer = None;
        return progress;
    }
    if timer
        .get_or_insert_with(|| Box::pin(time::sleep(IDLE_IO)))
        .as_mut()
        .poll(cx)
        .is_ready()
    {
        Poll::Ready(Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "Board peer stopped sending or receiving data",
        )))
    } else {
        Poll::Pending
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for BoardIoDeadline<S> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        let progress = Pin::new(&mut this.stream).poll_read(cx, buffer);
        with_deadline(progress, &mut this.read, cx)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for BoardIoDeadline<S> {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buffer: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        let progress = Pin::new(&mut this.stream).poll_write(cx, buffer);
        with_deadline(progress, &mut this.write, cx)
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        let progress = Pin::new(&mut this.stream).poll_flush(cx);
        with_deadline(progress, &mut this.write, cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().stream).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::BoardIoDeadline;
    use std::{io::ErrorKind, time::Duration};
    use tokio::io::{AsyncReadExt, AsyncWriteExt, duplex};

    #[tokio::test]
    async fn stalled_read_times_out_and_real_bytes_clear_its_idle_timer() {
        let (mut peer, stream) = duplex(16);
        let mut stream = BoardIoDeadline::new(stream);
        stream.read = Some(Box::pin(tokio::time::sleep(Duration::ZERO)));
        assert_eq!(
            stream.read_u8().await.unwrap_err().kind(),
            ErrorKind::TimedOut
        );

        peer.write_u8(7).await.unwrap();
        assert_eq!(stream.read_u8().await.unwrap(), 7);
        assert!(stream.read.is_none());
    }
}
