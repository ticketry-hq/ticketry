import type { PhoneDevice } from "../../runtime";
import { parsedDate, relativeTime, shortDate } from "../../shared/utilities/relativeDate";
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

/** `Paired 8 Dec · Last connected 2 hours ago` (or `Never`). */
export function pairedPhoneDates(device: PhoneDevice, now = new Date()): string {
  const issued = parsedDate(device.issuedAt);
  const last = parsedDate(device.lastConnectedAt);
  const paired = issued ? `Paired ${shortDate(issued, now)}` : null;
  const connected = `Last connected ${last ? relativeTime(last, now) : PHONE_COPY.devices.never}`;
  return [paired, connected].filter(Boolean).join(" · ");
}
