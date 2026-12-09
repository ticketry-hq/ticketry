// Studio chords pressed inside a T3 chat web view (agent-chat builds only).
//
// One local keyDown monitor. It acts only when the key window's first responder
// is inside a registered chat WKWebView that is visible; then a Studio chord
// (the Ghostty classifier plus the chat-only Cmd-Left/Cmd-Right tab keys) is
// reported and swallowed, after the main page is made first responder. Zoom
// (Cmd-plus, Cmd-minus, Cmd-0) is the exception, as in the Ghostty view: the
// keyboard stays in the chat while Studio zooms, and the chat page follows the
// page zoom (agent_chat_view_frame.m). A bare WKWebView ignores those keys.
// Every other key is returned unchanged, so typing, copy and paste, and T3's
// own keys keep working. The Ghostty classifier itself is not changed: a
// terminal keeps Cmd-Left/Cmd-Right as today.

#import <AppKit/AppKit.h>
#include <stdbool.h>
#include <stdint.h>

extern uint8_t muxed_ghostty_event_studio_chord(NSEvent *event);

typedef void (*muxed_chat_chord_callback)(void *context, uint8_t code, void *view);

enum {
  MUXED_CHAT_CHORD_ZOOM_IN = 14,
  MUXED_CHAT_CHORD_ZOOM_OUT = 15,
  MUXED_CHAT_CHORD_ZOOM_RESET = 16,
  MUXED_CHAT_CHORD_TAB_NEXT = 19,
  MUXED_CHAT_CHORD_TAB_PREVIOUS = 20,
};

static const uint16_t kMuxedLeftArrowKeyCode = 0x7B;
static const uint16_t kMuxedRightArrowKeyCode = 0x7C;

static id gMonitor;
static NSHashTable<NSView *> *gChatViews;
static __weak NSView *gMainView;
static muxed_chat_chord_callback gCallback;
static void *gContext;

static NSHashTable<NSView *> *muxed_chat_views(void) {
  if (!gChatViews) gChatViews = [NSHashTable weakObjectsHashTable];
  return gChatViews;
}

static uint8_t muxed_chat_chord(NSEvent *event) {
  NSEventModifierFlags chord =
      event.modifierFlags & (NSEventModifierFlagControl | NSEventModifierFlagCommand |
                             NSEventModifierFlagOption | NSEventModifierFlagShift);
  if (chord == NSEventModifierFlagCommand) {
    if (event.keyCode == kMuxedRightArrowKeyCode) return MUXED_CHAT_CHORD_TAB_NEXT;
    if (event.keyCode == kMuxedLeftArrowKeyCode) return MUXED_CHAT_CHORD_TAB_PREVIOUS;
  }
  return muxed_ghostty_event_studio_chord(event);
}

// Zoom keeps the keyboard where it is, so typing goes on after Cmd-plus.
static bool muxed_chat_chord_keeps_keyboard(uint8_t code) {
  return code >= MUXED_CHAT_CHORD_ZOOM_IN && code <= MUXED_CHAT_CHORD_ZOOM_RESET;
}

static NSView *muxed_chat_view_with_keyboard(NSWindow *window) {
  NSResponder *responder = window.firstResponder;
  if (![responder isKindOfClass:[NSView class]]) return nil;
  for (NSView *view in muxed_chat_views()) {
    if (view.window == window && !view.isHiddenOrHasHiddenAncestor &&
        [(NSView *)responder isDescendantOf:view])
      return view;
  }
  return nil;
}

void muxed_chat_key_monitor_install(muxed_chat_chord_callback callback, void *context,
                                    void *main_view) {
  if (gMonitor) return;
  gCallback = callback;
  gContext = context;
  gMainView = (__bridge NSView *)main_view;
  gMonitor = [NSEvent
      addLocalMonitorForEventsMatchingMask:NSEventMaskKeyDown
                                   handler:^NSEvent *(NSEvent *event) {
                                     NSView *chat = muxed_chat_view_with_keyboard(event.window);
                                     if (!chat) return event;
                                     uint8_t code = muxed_chat_chord(event);
                                     if (!code) return event;
                                     NSView *main = gMainView;
                                     if (main && !muxed_chat_chord_keeps_keyboard(code))
                                       [main.window makeFirstResponder:main];
                                     gCallback(gContext, code, (__bridge void *)chat);
                                     return nil;
                                   }];
}

void muxed_chat_key_monitor_register_view(void *view) {
  [muxed_chat_views() addObject:(__bridge NSView *)view];
}

void muxed_chat_key_monitor_unregister_view(void *view) {
  [muxed_chat_views() removeObject:(__bridge NSView *)view];
}

bool muxed_chat_view_holds_keyboard(void *view) {
  NSView *chat = (__bridge NSView *)view;
  NSResponder *responder = chat.window.firstResponder;
  return [responder isKindOfClass:[NSView class]] && [(NSView *)responder isDescendantOf:chat];
}

// WKWebsiteDataStore(forIdentifier:) needs macOS 14. Below it wry ignores the
// identifier and the chat page would share Ticketry's default cookie store.
bool muxed_chat_data_store_supported(void) {
  if (@available(macOS 14.0, *)) return true;
  return false;
}
