// AppKit owns composition before Ghostty can dispatch an explicit binding.
- (void)forwardKeyEvent:(NSEvent *)event {
  BOOL markedBefore = [self hasMarkedText];
  ghostty_input_key_s key = muxed_ghostty_key_event(
      event, event.isARepeat ? GHOSTTY_ACTION_REPEAT : GHOSTTY_ACTION_PRESS);
  // Preserve ordinary terminal control/Command protocols and held-key repeat
  // (Press-and-Hold would otherwise turn a repeat into an accent menu).
  // During composition, the input method still gets first refusal.
  if (!markedBefore &&
      (event.isARepeat ||
       (event.modifierFlags &
        (NSEventModifierFlagControl | NSEventModifierFlagCommand)))) {
    ghostty_surface_key(_surface, key);
    return;
  }

  _keyInputOwned = markedBefore;
  _keyCommandRequested = NO;
  _keyTextAccumulator = [[NSMutableArray alloc] init];
  BOOL handled = [self.inputContext handleEvent:event];
  NSString *text = [_keyTextAccumulator componentsJoinedByString:@""];
  BOOL inputOwned = _keyInputOwned || [self hasMarkedText] ||
      (handled && !_keyCommandRequested && _keyTextAccumulator.count == 0);

  if (inputOwned) {
    // Ownership is sticky for this key, including commit/cancel callbacks that
    // clear marked text. The pinned core dispatches bindings before checking
    // `composing`, so an IME-owned key must never reach its binding lookup.
    if (text.length > 0) muxed_ghostty_commit_text(_surface, text);
    // An input method that ends composition and then requests the key's own
    // command (Korean Enter, dead key + Return) has handed the key back. Its
    // event characters can repeat the committed text, so it carries none.
    if (_keyCommandRequested && ![self hasMarkedText]) {
      key.text = NULL;
      ghostty_surface_key(_surface, key);
    }
  } else {
    if (text.length > 0) key.text = text.UTF8String;
    ghostty_surface_key(_surface, key);
  }
  [_keyTextAccumulator release];
  _keyTextAccumulator = nil;
}
