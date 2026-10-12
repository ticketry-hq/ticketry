// NSTextInputClient composition forwarding for the hosted Ghostty view.

// Committed input-method text as key input. `ghostty_surface_text` is a paste
// and would be bracketed for prompts that enable it. No Mac key uses this
// code, so the unmodified event cannot match a terminal binding.
static const uint32_t kMuxedCommittedTextKeyCode = 0xFFFF;

static void muxed_ghostty_commit_text(ghostty_surface_t surface,
                                      NSString *text) {
  ghostty_input_key_s key = {0};
  key.action = GHOSTTY_ACTION_PRESS;
  key.keycode = kMuxedCommittedTextKeyCode;
  key.text = text.UTF8String;
  ghostty_surface_key(surface, key);
}

static NSString *muxed_ghostty_input_string(id value) {
  return [value isKindOfClass:[NSAttributedString class]]
             ? [(NSAttributedString *)value string]
             : (NSString *)value;
}

- (BOOL)hasMarkedText {
  return _markedText.length > 0;
}

- (NSRange)markedRange {
  return [self hasMarkedText] ? NSMakeRange(0, _markedText.length)
                              : NSMakeRange(NSNotFound, 0);
}

- (NSRange)selectedRange {
  return [self hasMarkedText] ? _markedSelectedRange
                              : NSMakeRange(NSNotFound, 0);
}

- (void)setMarkedText:(id)value
         selectedRange:(NSRange)selectedRange
       replacementRange:(NSRange)replacementRange {
  (void)replacementRange;
  if (!_acceptsInput || _surface == NULL) return;

  if (_keyTextAccumulator != nil) _keyInputOwned = YES;
  NSString *text = muxed_ghostty_input_string(value);
  [_markedText release];
  _markedText = [[NSMutableAttributedString alloc] initWithString:text];
  _markedSelectedRange = selectedRange;
  const char *utf8 = text.UTF8String;
  ghostty_surface_preedit(
      _surface, utf8,
      (uintptr_t)[text lengthOfBytesUsingEncoding:NSUTF8StringEncoding]);
}

// Local marked state and Ghostty's preedit clear together, even after input
// was disabled, so stale composition can never own later keys.
- (void)clearMarkedText {
  BOOL marked = [self hasMarkedText];
  [_markedText release];
  _markedText = nil;
  _markedSelectedRange = NSMakeRange(NSNotFound, 0);
  if (marked && _surface != NULL) ghostty_surface_preedit(_surface, "", 0);
}

// Losing first responder cancels composition with the input method as well.
- (void)discardComposition {
  if (![self hasMarkedText]) return;
  [self.inputContext discardMarkedText];
  [self clearMarkedText];
}

- (void)unmarkText {
  if (_keyTextAccumulator != nil) _keyInputOwned = YES;
  [self clearMarkedText];
}

- (NSArray<NSAttributedStringKey> *)validAttributesForMarkedText {
  return @[];
}

- (NSAttributedString *)attributedSubstringForProposedRange:(NSRange)range
                                                actualRange:(NSRangePointer)actualRange {
  if (![self hasMarkedText] || NSMaxRange(range) > _markedText.length)
    return nil;
  if (actualRange != NULL) *actualRange = range;
  return [_markedText attributedSubstringFromRange:range];
}

- (void)insertText:(id)value replacementRange:(NSRange)replacementRange {
  (void)replacementRange;
  // AppKit may clear its mutable commit buffer once this callback returns.
  NSString *text = [[muxed_ghostty_input_string(value) copy] autorelease];
  [self clearMarkedText];
  if (!_acceptsInput || _surface == NULL) return;
  if (_keyTextAccumulator != nil) {
    [_keyTextAccumulator addObject:text];
    return;
  }
  muxed_ghostty_commit_text(_surface, text);
}

- (NSUInteger)characterIndexForPoint:(NSPoint)point {
  (void)point;
  return NSNotFound;
}

- (NSRect)firstRectForCharacterRange:(NSRange)range
                          actualRange:(NSRangePointer)actualRange {
  (void)range;
  if (actualRange != NULL) *actualRange = NSMakeRange(NSNotFound, 0);
  if (!_acceptsInput || _surface == NULL || self.window == nil)
    return NSZeroRect;

  double x = 0;
  double y = 0;
  double width = 0;
  double height = 0;
  ghostty_surface_ime_point(_surface, &x, &y, &width, &height);
  NSRect local =
      NSMakeRect(x, self.bounds.size.height - y, width, height);
  return [self.window convertRectToScreen:[self convertRect:local toView:nil]];
}

- (void)doCommandBySelector:(SEL)selector {
  (void)selector;
  _keyCommandRequested = YES;
}
