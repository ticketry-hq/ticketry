/** Told the session once the launch has placed it. */
type CompleteTaskLaunch = (sessionId: string) => void;
type BeginTaskLaunch = () => CompleteTaskLaunch | void;

const shown = new Map<string, BeginTaskLaunch>();

/**
 * The workspace showing a ticket registers how to record a launch on it, so
 * a launch started elsewhere survives leaving and re-entering the ticket
 * without overriding a newer choice (CODING-1436). Returns its unregister.
 */
export function registerTaskLaunchIntent(taskId: string, begin: BeginTaskLaunch): () => void {
  shown.set(taskId, begin);
  return () => {
    if (shown.get(taskId) === begin) shown.delete(taskId);
  };
}

/** Records the launch intent now; nothing where no workspace shows the ticket. */
export function beginTaskLaunch(taskId: string): CompleteTaskLaunch | void {
  return shown.get(taskId)?.();
}
