//! The place a person is reading at, for the acceptance run: it scrolls a chat
//! away from its end and reads which row is at the top of the view.

use std::time::{Duration, Instant};

use tauri::{Runtime, Webview};

use super::acceptance_unused_view::answer;

/// Scrolls half a screen or more up; `short` when there is nothing to scroll.
const SCROLL_UP: &str = "(() => {
  const list = document.querySelector('.messages-timeline-scroll');
  if (!list || list.scrollHeight < list.clientHeight * 2) return 'short';
  list.scrollTop = (list.scrollHeight - list.clientHeight) / 2;
  return 'scrolled';
})()";
/// The topmost visible row and its distance from the top of the view.
const PLACE: &str = "(() => {
  const list = document.querySelector('.messages-timeline-scroll');
  if (!list) return '';
  const top = list.getBoundingClientRect().top;
  const row = [...list.querySelectorAll('[data-timeline-row-id]')]
    .map((element) => [element, element.getBoundingClientRect()])
    .filter(([, box]) => box.bottom > top)
    .sort((a, b) => a[1].top - b[1].top)[0];
  return row ? row[0].dataset.timelineRowId + '\\n' + Math.round(row[1].top - top) : '';
})()";
/// The page saves a position shortly after the last scroll.
const SAVE_TIME: Duration = Duration::from_millis(600);
const RETURN_LIMIT: Duration = Duration::from_secs(8);

type Place = (String, i64);

/// Leaves the chat scrolled up; `None` when it is too short to scroll.
pub(super) async fn scroll_up<R: Runtime>(chat: &Webview<R>) -> Option<Place> {
    if answer(chat, SCROLL_UP).await.as_deref() != Some("scrolled") {
        return None;
    }
    tokio::time::sleep(SAVE_TIME).await;
    place(chat).await
}

/// Whether the reopened chat goes back to `left_at`, as the report words it.
pub(super) async fn outcome<R: Runtime>(chat: &Webview<R>, left_at: Option<Place>) -> &'static str {
    let Some((row, top)) = left_at else {
        return "too short to scroll";
    };
    let deadline = Instant::now() + RETURN_LIMIT;
    while Instant::now() < deadline {
        let back = place(chat).await;
        if back.is_some_and(|(at, offset)| at == row && (offset - top).abs() <= 2) {
            return "kept";
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    "lost"
}

async fn place<R: Runtime>(chat: &Webview<R>) -> Option<Place> {
    let place = answer(chat, PLACE).await?;
    let (row, top) = place.split_once('\n')?;
    Some((row.to_owned(), top.parse().ok()?))
}
