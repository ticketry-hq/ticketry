import type { ActionResult, Connection } from "../phoneData";
import { failureMessage, notConnectedMessage, retryNeeds } from "./refusalMessages";

export const refused = (message: string) => ({ ok: false, message }) as const;
export const done = { ok: true, value: undefined } as const;

export type WhenLive = <T>(
  act: () => Promise<ActionResult<T>>,
  explain?: (error: unknown) => string,
  needs?: typeof retryNeeds,
) => Promise<ActionResult<T>>;

/** Runs a write while the Mac is connected. It never throws: a failure is a sentence to show. */
export function createWhenLive(connection: () => Connection): WhenLive {
  return async (act, explain = failureMessage, needs = retryNeeds) => {
    const offline = notConnectedMessage(connection());
    if (offline) return refused(offline);
    try {
      return await act();
    } catch (error) {
      return { ...refused(explain(error)), ...needs(error) };
    }
  };
}
