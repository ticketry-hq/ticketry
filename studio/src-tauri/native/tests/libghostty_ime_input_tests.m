#import <AppKit/AppKit.h>
#import <WebKit/WebKit.h>
#import <objc/runtime.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <termios.h>
#include <unistd.h>
#include "../libghostty_host.m"

static void require(bool condition, const char *message) {
  if (condition) return;
  fprintf(stderr, "%s\n", message);
  exit(1);
}
#include "libghostty_pty_capture.h"

// A scripted input method stands in for a live IME at AppKit's boundary: the
// production view still decides ownership from the NSTextInputClient calls.
typedef enum {
  SCRIPTED_IME_OFF,
  SCRIPTED_IME_COMMIT,
  SCRIPTED_IME_COMPOSE,
  SCRIPTED_IME_COMMIT_THEN_COMMAND,
} scripted_ime_e;

static scripted_ime_e scripted_ime = SCRIPTED_IME_OFF;

@interface ScriptedInputContext : NSTextInputContext
@end

@implementation ScriptedInputContext
- (BOOL)handleEvent:(NSEvent *)event {
  id<NSTextInputClient> client = (id<NSTextInputClient>)self.client;
  NSRange none = NSMakeRange(NSNotFound, 0);
  if (scripted_ime == SCRIPTED_IME_COMMIT) {
    // AppKit's text input stack reuses its mutable commit buffer after the
    // callback returns, as observed with live dead-key composition.
    NSMutableString *buffer = [NSMutableString stringWithString:@"かな"];
    [client insertText:buffer replacementRange:none];
    [buffer setString:@""];
    return YES;
  }
  if (scripted_ime == SCRIPTED_IME_COMMIT_THEN_COMMAND) {
    // Korean Enter and dead key + Return commit, then return the key's command.
    [client insertText:@"한" replacementRange:none];
    [client doCommandBySelector:@selector(insertNewline:)];
    return YES;
  }
  if (scripted_ime == SCRIPTED_IME_COMPOSE) {
    [client setMarkedText:@"か" selectedRange:NSMakeRange(1, 0)
         replacementRange:none];
    return YES;
  }
  return [super handleEvent:event];
}
@end

@interface ScriptedInputGhosttyView : MuxedGhosttyView
@end

@implementation ScriptedInputGhosttyView
- (NSTextInputContext *)inputContext {
  static ScriptedInputContext *context = nil;
  if (scripted_ime == SCRIPTED_IME_OFF) return [super inputContext];
  if (context == nil) context = [[ScriptedInputContext alloc] initWithClient:self];
  return context;
}
@end

static ghostty_app_t test_app;
static const char *capture_directory;
static unsigned char expected[256];
static size_t expected_length = 0;

static NSEvent *key_event(NSString *characters, NSString *unmodified,
                          NSEventModifierFlags modifiers, unsigned short code) {
  return [NSEvent keyEventWithType:NSEventTypeKeyDown location:NSZeroPoint
                   modifierFlags:modifiers timestamp:0 windowNumber:0
                         context:nil characters:characters
      charactersIgnoringModifiers:unmodified isARepeat:NO keyCode:code];
}

static NSEvent *enter_event(NSEventModifierFlags modifiers) {
  return key_event(@"\r", @"\r", modifiers, 0x24);
}

// Wait for quiet output so a leaked or extra byte cannot arrive after the check.
static void expect_appended(const char *bytes, size_t length) {
  require(expected_length + length <= sizeof(expected),
          "PTY expectation buffer overflow");
  memcpy(expected + expected_length, bytes, length);
  expected_length += length;
  expect_bytes(test_app, capture_directory, (const char *)expected,
               expected_length);
  unsigned char actual[256];
  size_t count = settled_bytes(test_app, capture_directory, actual,
                               sizeof(actual));
  if (count == expected_length) return;
  fprintf(stderr, "unexpected trailing PTY bytes:");
  for (size_t index = expected_length; index < count; index++)
    fprintf(stderr, " %02x", actual[index]);
  fprintf(stderr, "\n");
  exit(1);
}

static void print_hex(const char *name, const unsigned char *bytes,
                      size_t length) {
  printf("  %-16s", name);
  if (length == 0) printf(" (no bytes)");
  for (size_t index = 0; index < length; index++)
    printf(" %02x", bytes[index]);
  printf("\n");
}

// Ctrl/Alt/Cmd keys must encode exactly as the pre-IME direct dispatch did.
static void expect_direct_dispatch_parity(MuxedGhosttyView *view,
                                          NSEvent *event, const char *name) {
  unsigned char bytes[256];
  size_t before = settled_bytes(test_app, capture_directory, bytes,
                                sizeof(bytes));
  require(before == expected_length, "unexpected PTY bytes before parity");
  [view keyDown:event];
  size_t production = settled_bytes(test_app, capture_directory, bytes,
                                    sizeof(bytes));
  ghostty_surface_key(view->_surface,
                      muxed_ghostty_key_event(event, GHOSTTY_ACTION_PRESS));
  size_t direct = settled_bytes(test_app, capture_directory, bytes,
                                sizeof(bytes));
  size_t produced = production - before;
  if (direct - production != produced ||
      memcmp(bytes + before, bytes + production, produced) != 0) {
    print_hex("production", bytes + before, produced);
    print_hex("direct", bytes + production, direct - production);
    fprintf(stderr, "%s changed from direct Ghostty dispatch\n", name);
    exit(1);
  }
  print_hex(name, bytes + before, produced);
  memcpy(expected + expected_length, bytes + before, direct - before);
  expected_length = direct;
}

int main(int argc, char **argv) {
  if (argc == 3 && strcmp(argv[1], "--capture") == 0)
    return capture_input(argv[2]);
  require(argc == 3, "usage: test <ghostty.conf> <capture-directory>");
  @autoreleasepool {
    [NSApplication sharedApplication];
    char *arguments[] = {"ticketry-ime-input-test", NULL};
    require(ghostty_init(1, arguments) == GHOSTTY_SUCCESS,
            "pinned Ghostty initialization failed");
    ghostty_config_t config = ghostty_config_new();
    ghostty_config_load_file(config, argv[1]);
    ghostty_config_finalize(config);
    require(ghostty_config_diagnostics_count(config) == 0,
            "Ticketry Ghostty configuration has diagnostics");
    ghostty_runtime_config_s callbacks = {
        .wakeup_cb = runtime_wakeup, .action_cb = runtime_action,
        .read_clipboard_cb = runtime_read_clipboard,
        .confirm_read_clipboard_cb = runtime_confirm_clipboard,
        .write_clipboard_cb = runtime_write_clipboard};
    MuxedGhosttyRuntime runtime = {.config = config};
    callbacks.userdata = &runtime;
    runtime.app = ghostty_app_new(&callbacks, config);
    require(runtime.app != NULL, "pinned Ghostty app creation failed");
    test_app = runtime.app;
    capture_directory = argv[2];
    NSWindow *window = [[NSWindow alloc]
        initWithContentRect:NSMakeRect(0, 0, 400, 200)
                  styleMask:NSWindowStyleMaskBorderless
                    backing:NSBackingStoreBuffered defer:NO];
    WKWebView *webview = [[WKWebView alloc] initWithFrame:window.contentView.bounds];
    [window.contentView addSubview:webview];
    char command[8192];
    snprintf(command, sizeof(command), "'%s' --capture '%s'", argv[0], argv[2]);
    MuxedGhosttyView *view = [[MuxedGhosttyView alloc]
        initWithRuntime:&runtime parent:webview command:command
        processExitCallback:NULL processExitContext:NULL];
    require(view != nil, "production Ghostty view creation failed");
    view.frame = window.contentView.bounds;
    view.hidden = NO;
    view->_acceptsInput = YES;
    [window makeFirstResponder:view];
    wait_for_ready(runtime.app, argv[2]);

    // Ordinary keys keep the bundled binding and plain Enter.
    [view keyDown:enter_event(NSEventModifierFlagShift)];
    expect_appended("\x1b\r", 2);
    [view keyDown:enter_event(0)];
    expect_appended("\r", 1);

    expect_direct_dispatch_parity(
        view, enter_event(NSEventModifierFlagControl), "Ctrl+Enter");
    expect_direct_dispatch_parity(
        view, enter_event(NSEventModifierFlagControl | NSEventModifierFlagShift),
        "Ctrl+Shift+Enter");
    expect_direct_dispatch_parity(
        view, enter_event(NSEventModifierFlagOption), "Alt+Enter");
    expect_direct_dispatch_parity(
        view, enter_event(NSEventModifierFlagOption | NSEventModifierFlagShift),
        "Alt+Shift+Enter");
    expect_direct_dispatch_parity(
        view, enter_event(NSEventModifierFlagCommand), "Cmd+Enter");
    expect_direct_dispatch_parity(
        view, enter_event(NSEventModifierFlagCommand | NSEventModifierFlagShift),
        "Cmd+Shift+Enter");
    expect_direct_dispatch_parity(
        view, key_event(@"\x03", @"c", NSEventModifierFlagControl, 0x08),
        "Ctrl+C");
    expect_direct_dispatch_parity(
        view, key_event(@"å", @"a", NSEventModifierFlagOption, 0x00), "Alt+A");

    // Active marked text owns Shift+Enter; nothing reaches the binding.
    SEL mark = @selector(setMarkedText:selectedRange:replacementRange:);
    // On the old host this selector is absent; exercising its keyDown still
    // reproduces the concrete ESC CR leak instead of failing at compilation.
    if ([view respondsToSelector:mark])
      [(id<NSTextInputClient>)view setMarkedText:@"かな"
            selectedRange:NSMakeRange(2, 0)
          replacementRange:NSMakeRange(NSNotFound, 0)];
    [view keyDown:enter_event(NSEventModifierFlagShift)];
    expect_appended("", 0);
    require([view respondsToSelector:mark],
            "production host is missing NSTextInputClient composition");
    [(id<NSTextInputClient>)view unmarkText];
    expect_appended("", 0);

    // An input method that commits its marked text on Shift+Enter sends only
    // the committed text, although the commit clears marked text mid-key.
    object_setClass(view, [ScriptedInputGhosttyView class]);
    [(id<NSTextInputClient>)view setMarkedText:@"かな"
          selectedRange:NSMakeRange(2, 0)
        replacementRange:NSMakeRange(NSNotFound, 0)];
    scripted_ime = SCRIPTED_IME_COMMIT;
    [view keyDown:enter_event(NSEventModifierFlagShift)];
    expect_appended("かな", strlen("かな"));
    require(![view hasMarkedText], "scripted commit left marked text");

    // A commit that hands the key back keeps Enter and Shift+Enter after it.
    scripted_ime = SCRIPTED_IME_COMMIT_THEN_COMMAND;
    [(id<NSTextInputClient>)view setMarkedText:@"하"
          selectedRange:NSMakeRange(1, 0)
        replacementRange:NSMakeRange(NSNotFound, 0)];
    // Live dead key + Return events also carry the composed character.
    [view keyDown:key_event(@"한", @"\r", 0, 0x24)];
    expect_appended("한\r", strlen("한\r"));
    [(id<NSTextInputClient>)view setMarkedText:@"하"
          selectedRange:NSMakeRange(1, 0)
        replacementRange:NSMakeRange(NSNotFound, 0)];
    [view keyDown:enter_event(NSEventModifierFlagShift)];
    expect_appended("한\x1b\r", strlen("한\x1b\r"));

    // An input method that starts composing on Shift+Enter owns the key.
    scripted_ime = SCRIPTED_IME_COMPOSE;
    [view keyDown:enter_event(NSEventModifierFlagShift)];
    expect_appended("", 0);
    require([view hasMarkedText], "scripted composition did not mark text");
    [(id<NSTextInputClient>)view unmarkText];

    // Held keys repeat in the terminal; Press-and-Hold never takes a repeat
    // that arrives without marked text.
    [view keyDown:[NSEvent keyEventWithType:NSEventTypeKeyDown
                                   location:NSZeroPoint modifierFlags:0
                                  timestamp:0 windowNumber:0 context:nil
                                 characters:@"e" charactersIgnoringModifiers:@"e"
                                  isARepeat:YES keyCode:0x0E]];
    expect_appended("e", 1);
    require(![view hasMarkedText], "a key repeat started composition");

    // Losing input (overlay or tab switch) discards composition, so stale
    // marked text cannot own every later key.
    [(id<NSTextInputClient>)view setMarkedText:@"か"
          selectedRange:NSMakeRange(1, 0)
        replacementRange:NSMakeRange(NSNotFound, 0)];
    view->_acceptsInput = NO;
    [window makeFirstResponder:webview];
    require(![view hasMarkedText], "composition survived losing input");
    view->_acceptsInput = YES;
    [window makeFirstResponder:view];
    scripted_ime = SCRIPTED_IME_OFF;
    object_setClass(view, [MuxedGhosttyView class]);
    [view keyDown:enter_event(0)];
    expect_appended("\r", 1);

    // Ownership is per key: the next ordinary Shift+Enter is bound again.
    scripted_ime = SCRIPTED_IME_OFF;
    object_setClass(view, [MuxedGhosttyView class]);
    [view keyDown:enter_event(NSEventModifierFlagShift)];
    expect_appended("\x1b\r", 2);

    ghostty_surface_free(view->_surface);
    view->_surface = NULL;
    [view release];
    [webview release];
    [window release];
    ghostty_app_free(runtime.app);
    ghostty_config_free(config);
    puts("native production host IME: no ESC CR during marked/consumed input; "
         "normal Shift+Enter/Enter and Ctrl/Alt/Cmd preserved; UTF-8 committed "
         "once");
  }
  return 0;
}
