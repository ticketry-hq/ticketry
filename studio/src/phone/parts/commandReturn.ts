import type { KeyboardEvent } from "react";

/**
 * Command-Return presses the form's own button from any of its fields, also
 * from one where Return alone adds a line. A button that is off stays off.
 */
export function submitOnCommandReturn(event: KeyboardEvent<HTMLElement>): void {
  if (event.key !== "Enter" || !event.metaKey || event.defaultPrevented || event.nativeEvent.isComposing) return;
  const form = (event.target as HTMLElement).closest("form");
  if (!form) return;
  // A browser may submit by itself too, and would then do it twice.
  event.preventDefault();
  form.querySelector<HTMLButtonElement>("button[type=submit]")?.click();
}
