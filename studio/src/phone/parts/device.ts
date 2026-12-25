/** An iPad's page says it is a Mac, but no Mac has a touch screen. */
export function isIpad({ userAgent, maxTouchPoints }: Pick<Navigator, "userAgent" | "maxTouchPoints"> = navigator): boolean {
  return /iPad/.test(userAgent) || (/Macintosh/.test(userAgent) && maxTouchPoints > 1);
}

/** What the app calls the device it is on: “this iPad”, “this iPhone”. */
export function deviceWord(device: Pick<Navigator, "userAgent" | "maxTouchPoints"> = navigator): string {
  if (isIpad(device)) return "iPad";
  return /iPhone/.test(device.userAgent) ? "iPhone" : "device";
}
