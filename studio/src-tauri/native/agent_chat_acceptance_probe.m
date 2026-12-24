// Acceptance-only probes for T3 chat views (desktop-acceptance plus
// agent-chat builds). The in-app driver reads what AppKit really shows and
// posts real key events, so the report does not trust Ticketry's own
// bookkeeping. Never compiled into desktop:dev or release builds.

#import <AppKit/AppKit.h>
#include <stdbool.h>
#include <signal.h>
#include <stdint.h>

// The process running `view`'s page, or 0 when WebKit does not say.
int32_t muxed_chat_probe_page_process(void *view) {
  NSView *web = (__bridge NSView *)view;
  if (![web respondsToSelector:NSSelectorFromString(@"_webProcessIdentifier")]) return 0;
  return [[web valueForKey:@"_webProcessIdentifier"] intValue];
}

bool muxed_chat_probe_process_runs(int32_t process) {
  return kill(process, 0) == 0;
}

bool muxed_chat_probe_view_hidden(void *view) {
  return ((__bridge NSView *)view).isHiddenOrHasHiddenAncestor;
}

// Posts one keyDown to the window holding `view`, through the same queue a
// real key press uses, so local event monitors see it.
bool muxed_chat_probe_post_key(void *view, uint16_t key_code, uint16_t character, bool command) {
  NSWindow *window = ((__bridge NSView *)view).window;
  if (!window) return false;
  NSString *characters = [NSString stringWithCharacters:&character length:1];
  NSEventModifierFlags flags = command ? NSEventModifierFlagCommand : 0;
  NSEvent *event = [NSEvent keyEventWithType:NSEventTypeKeyDown
                                    location:NSZeroPoint
                               modifierFlags:flags
                                   timestamp:NSProcessInfo.processInfo.systemUptime
                                windowNumber:window.windowNumber
                                     context:nil
                                  characters:characters
                 charactersIgnoringModifiers:characters
                                   isARepeat:NO
                                     keyCode:key_code];
  if (!event) return false;
  [NSApp postEvent:event atStart:NO];
  return true;
}
