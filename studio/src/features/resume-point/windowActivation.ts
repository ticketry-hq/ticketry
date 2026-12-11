import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

export function browserWindowActive(): boolean {
  return document.visibilityState === "visible" && document.hasFocus();
}

/** Read desktop focus from the window, including when an embedded chat view owns keyboard input. */
export function watchWindowActivation(onActivate: () => void, onDeactivate: () => void) {
  const appWindow = desktopWindow();
  let nativeFocus = browserWindowActive();
  let generation = 0;
  let disposed = false;
  let unlisten: (() => void) | undefined;
  const active = () => appWindow
    ? nativeFocus && document.visibilityState === "visible"
    : browserWindowActive();
  const report = () => { if (!disposed) (active() ? onActivate : onDeactivate)(); };
  const focus = () => { if (!appWindow) report(); };
  window.addEventListener("focus", focus);
  window.addEventListener("blur", focus);
  document.addEventListener("visibilitychange", report);
  if (appWindow) {
    void appWindow.onFocusChanged(({ payload }) => {
      generation += 1;
      nativeFocus = payload;
      report();
    }).then((stop) => {
      if (disposed) stop();
      else {
        unlisten = stop;
        const request = generation;
        void appWindow.isFocused().then((focused) => {
          if (disposed || request !== generation) return;
          nativeFocus = focused;
          report();
        }).catch(() => {});
      }
    }).catch(() => {});
  } else {
    queueMicrotask(report);
  }
  return {
    active,
    stop() {
      disposed = true;
      unlisten?.();
      window.removeEventListener("focus", focus);
      window.removeEventListener("blur", focus);
      document.removeEventListener("visibilitychange", report);
    },
  };
}

function desktopWindow() {
  try {
    return isTauri() ? getCurrentWindow() : null;
  } catch {
    return null;
  }
}
