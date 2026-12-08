import type { PhoneDevice } from "../../runtime";
import { PHONE_COPY } from "./phonePairingCopy";

/** Browsers the T3 app itself reports, left out of the row text. */
const T3_APP_BROWSERS = new Set(["t3", "t3 app", "t3 code", "expo"]);

/** `iPhone · iOS 18`, with the browser only when it is not the T3 app. */
export function pairedPhoneName(device: PhoneDevice): string {
  const browser = device.browser && !T3_APP_BROWSERS.has(device.browser.trim().toLowerCase())
    ? device.browser
    : null;
  return [device.deviceType || PHONE_COPY.devices.fallbackName, device.os, browser]
    .filter(Boolean)
    .join(" · ");
}

function parsed(value: string | null): Date | null {
  if (!value) return null;
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? null : date;
}

/** `8 Dec`, with the year when it is not this year. */
export function shortDate(date: Date, now: Date): string {
  return new Intl.DateTimeFormat("en-GB", {
    day: "numeric",
    month: "short",
    ...(date.getFullYear() === now.getFullYear() ? {} : { year: "numeric" }),
  }).format(date);
}

const UNITS: ReadonlyArray<[Intl.RelativeTimeFormatUnit, number]> = [
  ["day", 86_400_000],
  ["hour", 3_600_000],
  ["minute", 60_000],
];

/** `2 hours ago`, `just now` under a minute. */
export function relativeTime(date: Date, now: Date): string {
  const elapsed = now.getTime() - date.getTime();
  const format = new Intl.RelativeTimeFormat("en", { numeric: "auto" });
  for (const [unit, size] of UNITS) {
    if (Math.abs(elapsed) >= size) return format.format(-Math.round(elapsed / size), unit);
  }
  return "just now";
}

/** `Paired 8 Dec · Last connected 2 hours ago` (or `Never`). */
export function pairedPhoneDates(device: PhoneDevice, now = new Date()): string {
  const issued = parsed(device.issuedAt);
  const last = parsed(device.lastConnectedAt);
  const paired = issued ? `Paired ${shortDate(issued, now)}` : null;
  const connected = `Last connected ${last ? relativeTime(last, now) : PHONE_COPY.devices.never}`;
  return [paired, connected].filter(Boolean).join(" · ");
}
