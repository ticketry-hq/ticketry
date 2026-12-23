// Ends the page of a T3 chat web view that is being closed (agent-chat builds
// only).
//
// wry keeps every web view it closes: InnerWebView's Drop takes the view out
// of the window and retains it for good. The page inside then runs on, and its
// web process holds the chat's 125 to 320 MB until Ticketry quits. WebKit ends
// a page only with its view or on -_close, so this sends -_close. It is not
// public API; a WebKit without it leaves the page as wry does.

#import <AppKit/AppKit.h>
#import <WebKit/WebKit.h>

@interface WKWebView (TicketryChatViewEnding)
- (void)_close;
@end

// Ends `chat_view`'s page after `delay_seconds`, in which the page can finish
// saving what was just typed. Must run on AppKit's main thread while the view
// is still in the window.
void muxed_chat_view_end_page(void *chat_view, double delay_seconds) {
  NSView *view = (__bridge NSView *)chat_view;
  if (![view isKindOfClass:[WKWebView class]]) return;
  WKWebView *web = (WKWebView *)view;
  if (![web respondsToSelector:@selector(_close)]) return;
  dispatch_after(
      dispatch_time(DISPATCH_TIME_NOW, (int64_t)(delay_seconds * NSEC_PER_SEC)),
      dispatch_get_main_queue(), ^{
        [web _close];
      });
}
