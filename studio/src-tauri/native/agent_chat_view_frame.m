// Places a T3 chat web view over the rectangle Ticketry's main page measured
// (agent-chat builds only).
//
// The page sends its chat body's getBoundingClientRect: CSS pixels relative to
// WebKit's safe content viewport, plus that viewport's CSS size. wry's
// set_bounds flips y against the chat view's superview, which ignores the
// window's title-bar inset on the main page and the page zoom, so the view
// landed a title bar too high. This maps the rectangle exactly as the native
// terminal does (muxed_ghostty_view_set_frame): into the main WKWebView's
// safeAreaRect (its bounds when that is empty), scaled by the safe area's size
// over the CSS viewport (page zoom), flipped for the main view's coordinate
// system, then converted into the chat view's own superview.

#import <AppKit/AppKit.h>
#include <stdbool.h>

// The page rectangle in `page`'s own coordinates; NSZeroRect when the viewport
// size is not positive.
static NSRect muxed_chat_page_rect(NSView *page, double x, double y,
                                   double width, double height,
                                   double viewport_width,
                                   double viewport_height) {
  if (viewport_width <= 0 || viewport_height <= 0) return NSZeroRect;
  NSRect viewport = page.safeAreaRect;
  if (viewport.size.width <= 0 || viewport.size.height <= 0)
    viewport = page.bounds;
  double scale_x = viewport.size.width / viewport_width;
  double scale_y = viewport.size.height / viewport_height;
  NSRect frame = NSMakeRect(NSMinX(viewport) + x * scale_x, 0,
                            width * scale_x, height * scale_y);
  if (page.isFlipped)
    frame.origin.y = NSMinY(viewport) + y * scale_y;
  else
    frame.origin.y = NSMaxY(viewport) - (y + height) * scale_y;
  return frame;
}

// Sets `chat_view`'s frame. Must run on AppKit's main thread. Without a main
// view the chat view's superview bounds stand in as the viewport (not exact).
// Returns false when nothing was placed.
bool muxed_chat_view_set_frame(void *chat_view, void *main_view, double x,
                               double y, double width, double height,
                               double viewport_width, double viewport_height) {
  NSView *chat = (__bridge NSView *)chat_view;
  if (chat == nil || chat.superview == nil) return false;
  NSView *page = main_view ? (__bridge NSView *)main_view : chat.superview;
  if (page.window != nil && page.window != chat.window) return false;
  if (viewport_width <= 0 || viewport_height <= 0) return false;
  NSRect frame = muxed_chat_page_rect(page, x, y, width, height,
                                      viewport_width, viewport_height);
  chat.frame = [page convertRect:frame toView:chat.superview];
  return true;
}
