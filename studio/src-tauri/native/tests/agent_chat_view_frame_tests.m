// Chat view placement in AppKit coordinates. The main page sits in a window
// with a 32 pt safe-area inset at the top (the title bar of a full-size-content
// window); the chat view is a sibling in another superview. A page rectangle
// must land where the main page drew it: below the inset, scaled by page zoom,
// whichever way the main view and the chat's superview are flipped. wry's
// set_bounds flipped against the superview and left the view 32 pt too high,
// and its bounds() readback undoes the same flip, so only window coordinates
// tell the two apart.

#import <AppKit/AppKit.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>

#include "../agent_chat_view_frame.m"

static const double kWidth = 1000;
static const double kHeight = 700;
static const double kInset = 32;

@interface MuxedTestFlippedView : NSView
@end

@implementation MuxedTestFlippedView
- (BOOL)isFlipped {
  return YES;
}
@end

static void require(bool condition, const char *message) {
  if (condition) return;
  fprintf(stderr, "agent chat view frame test failed: %s\n", message);
  exit(1);
}

static bool near(double a, double b) { return fabs(a - b) <= 1.0; }

static void require_window_rect(NSView *chat, NSRect expected,
                                const char *name) {
  NSRect actual = [chat convertRect:chat.bounds toView:nil];
  if (near(NSMinX(actual), NSMinX(expected)) &&
      near(NSMinY(actual), NSMinY(expected)) &&
      near(NSWidth(actual), NSWidth(expected)) &&
      near(NSHeight(actual), NSHeight(expected)))
    return;
  fprintf(stderr,
          "agent chat view frame test failed: %s: window rect "
          "{%.1f, %.1f, %.1f, %.1f}, expected {%.1f, %.1f, %.1f, %.1f}\n",
          name, NSMinX(actual), NSMinY(actual), NSWidth(actual),
          NSHeight(actual), NSMinX(expected), NSMinY(expected),
          NSWidth(expected), NSHeight(expected));
  exit(1);
}

// A window whose main page has the title-bar inset, and a chat view in a
// separate superview. Returns the chat view; `main` receives the page.
static NSView *make_window(bool main_flipped, bool host_flipped,
                           NSView **main, NSWindow **window_out) {
  NSRect bounds = NSMakeRect(0, 0, kWidth, kHeight);
  NSWindow *window = [[NSWindow alloc]
      initWithContentRect:bounds
                styleMask:NSWindowStyleMaskBorderless
                  backing:NSBackingStoreBuffered
                    defer:NO];
  NSView *content = [[NSView alloc] initWithFrame:bounds];
  window.contentView = content;
  NSView *page = main_flipped ? [[MuxedTestFlippedView alloc] initWithFrame:bounds]
                              : [[NSView alloc] initWithFrame:bounds];
  page.additionalSafeAreaInsets = NSEdgeInsetsMake(kInset, 0, 0, 0);
  NSView *container = [[NSView alloc] initWithFrame:bounds];
  [container addSubview:page];
  [content addSubview:container];
  NSView *host = host_flipped ? [[MuxedTestFlippedView alloc] initWithFrame:bounds]
                              : [[NSView alloc] initWithFrame:bounds];
  [content addSubview:host];
  NSView *chat = [[NSView alloc] initWithFrame:NSMakeRect(0, 0, 1, 1)];
  [host addSubview:chat];
  require(near(NSHeight(page.safeAreaRect), kHeight - kInset),
          "the main page has no title-bar safe-area inset");
  *main = page;
  *window_out = window;
  return chat;
}

static void test_placement(bool main_flipped, bool host_flipped,
                           const char *name) {
  NSView *main = nil;
  NSWindow *window = nil;
  NSView *chat = make_window(main_flipped, host_flipped, &main, &window);
  // A body 40 CSS px below the page top, ending 28 px above the bottom.
  require(muxed_chat_view_set_frame((__bridge void *)chat, (__bridge void *)main,
                                    0, 40, kWidth, 600, kWidth,
                                    kHeight - kInset),
          "an unzoomed frame was refused");
  // Bottom-left window coordinates: 700 - 32 - 40 - 600 = 28.
  require_window_rect(chat, NSMakeRect(0, 28, kWidth, 600), name);

  // Page zoom 125%: the CSS viewport is the safe area over 1.25.
  double zoom = 1.25;
  require(muxed_chat_view_set_frame((__bridge void *)chat, (__bridge void *)main,
                                    8, 32, 400, 480, kWidth / zoom,
                                    (kHeight - kInset) / zoom),
          "a zoomed frame was refused");
  // x 8*1.25 = 10, y 32*1.25 = 40, 500 x 600 points.
  require_window_rect(chat, NSMakeRect(10, 28, 500, 600), name);
  (void)window;
}

static void test_refusals(void) {
  NSView *main = nil;
  NSWindow *window = nil;
  NSView *chat = make_window(false, false, &main, &window);
  require(!muxed_chat_view_set_frame((__bridge void *)chat, (__bridge void *)main,
                                     0, 0, 10, 10, 0, 10),
          "a zero viewport was applied");
  NSView *orphan = [[NSView alloc] initWithFrame:NSMakeRect(0, 0, 1, 1)];
  require(!muxed_chat_view_set_frame((__bridge void *)orphan,
                                     (__bridge void *)main, 0, 0, 10, 10, 10,
                                     10),
          "a view without a superview was placed");
  (void)window;
}

int main(void) {
  @autoreleasepool {
    [NSApplication sharedApplication];
    test_placement(false, false, "unflipped page, unflipped superview");
    test_placement(true, false, "flipped page, unflipped superview");
    test_placement(false, true, "unflipped page, flipped superview");
    test_placement(true, true, "flipped page, flipped superview");
    test_refusals();
  }
  printf("agent chat view frame tests passed\n");
  return 0;
}
