/** One cancellation boundary for a sweep, including startup and final cleanup. */
export function createSweepCancellation(externalSignal) {
  const controller = new AbortController();
  let interrupted = false, userSignal;
  const abort = reason => controller.abort(reason);
  function interrupt(name, reason = new Error(`Sweep interrupted by ${name}`)) {
    interrupted = true;
    userSignal ??= name;
    abort(reason);
  }
  const onInterrupt = () => interrupt('SIGINT');
  const onTerminate = () => interrupt('SIGTERM');
  const onExternalAbort = () => interrupt(undefined, externalSignal.reason);
  process.on('SIGINT', onInterrupt);
  process.on('SIGTERM', onTerminate);
  externalSignal?.addEventListener('abort', onExternalAbort, { once: true });
  if (externalSignal?.aborted) onExternalAbort();
  return {
    signal: controller.signal, abort,
    get interrupted() { return interrupted; },
    get userSignal() { return userSignal; },
    get exitCode() { return interrupted ? (userSignal === 'SIGTERM' ? 143 : 130) : undefined; },
    dispose() {
      process.removeListener('SIGINT', onInterrupt);
      process.removeListener('SIGTERM', onTerminate);
      externalSignal?.removeEventListener('abort', onExternalAbort);
    },
  };
}
