let tail: Promise<unknown> = Promise.resolve();

/**
 * Runs instant launch saves one at a time. The starter prompt and the default
 * host save the same row, and each sends the other's last saved value; in
 * order, a host save sends the prompt the previous save stored.
 */
export function enqueueInstantLaunchSave<T>(write: () => Promise<T>): Promise<T> {
  const run = tail.then(write);
  tail = run.catch(() => undefined);
  return run;
}
