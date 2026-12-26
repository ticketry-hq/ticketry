/** Whole seconds until `expiresAt` (milliseconds), never negative. */
export function secondsUntil(expiresAt: number): number {
  return Math.max(0, Math.ceil((expiresAt - Date.now()) / 1000));
}

/** `Expires in 4:59` from whole seconds left. */
export function expiresInCopy(secondsLeft: number): string {
  const seconds = Math.max(0, secondsLeft);
  return `Expires in ${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}

/** Announced at whole minutes left only. */
export function minutesLeftCopy(minutes: number): string {
  return minutes === 1 ? "1 minute left" : `${minutes} minutes left`;
}
