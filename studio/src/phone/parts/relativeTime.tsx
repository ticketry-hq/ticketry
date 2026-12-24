import { useSyncExternalStore } from "react";

const MINUTE = 60_000;
/** Often enough that "now" becomes "1m" without a visible lag. */
const TICK_MS = 10_000;

const listeners = new Set<() => void>();
let timer: ReturnType<typeof setInterval> | null = null;

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  timer ??= setInterval(() => listeners.forEach((tell) => tell()), TICK_MS);
  return () => {
    listeners.delete(listener);
    if (listeners.size || !timer) return;
    clearInterval(timer);
    timer = null;
  };
}

/** `now`, `6m`, `3h`, `2d`. Empty when the time is unknown. */
export function relativeTime(at: string, now = Date.now()): string {
  const elapsed = now - Date.parse(at);
  if (Number.isNaN(elapsed)) return "";
  const minutes = Math.floor(elapsed / MINUTE);
  if (minutes < 1) return "now";
  if (minutes < 60) return `${minutes}m`;
  const hours = Math.floor(minutes / 60);
  return hours < 24 ? `${hours}h` : `${Math.floor(hours / 24)}d`;
}

/** How long ago, kept current. Only this text redraws, and only when it changes. */
export function Since({ at }: { at: string }) {
  return <>{useSyncExternalStore(subscribe, () => relativeTime(at))}</>;
}

/** `9:38 AM`, with the day in front when it was not today. */
export function clockTime(at: string, now = new Date()): string {
  const date = new Date(at);
  if (Number.isNaN(date.getTime())) return "a while ago";
  const time = date.toLocaleTimeString("en-US", { hour: "numeric", minute: "2-digit" });
  if (date.toDateString() === now.toDateString()) return time;
  return `${date.toLocaleDateString("en-US", { month: "short", day: "numeric" })}, ${time}`;
}
