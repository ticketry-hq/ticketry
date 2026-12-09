/**
 * Studio's page zoom, reached from a native view that holds the keyboard.
 *
 * The desktop shell zooms the main page on Command-plus, Command-minus and
 * Command-0 (`zoomHotkeysEnabled`), but only for keys that reach the main
 * page. A native terminal or chat view reports the chord instead, and this
 * replays it on the page as that key. The terminal's font and the chat page
 * follow the new zoom when their frames are next placed.
 */

export type AppZoomChord = "zoom-in" | "zoom-out" | "zoom-reset";

const ZOOM_KEYS: Record<AppZoomChord, string> = {
  "zoom-in": "+",
  "zoom-out": "-",
  "zoom-reset": "0",
};

export function isAppZoomChord(chord: string | undefined): chord is AppZoomChord {
  return chord === "zoom-in" || chord === "zoom-out" || chord === "zoom-reset";
}

export function runAppZoomChord(chord: AppZoomChord): void {
  window.dispatchEvent(new KeyboardEvent("keydown", { key: ZOOM_KEYS[chord], metaKey: true }));
}
