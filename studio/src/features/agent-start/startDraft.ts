import type { LaunchChoice } from "../../runtime/launchOptions";
import { createApolloStore } from "../../shared/apollo/localState";
import type { ChosenRunHost } from "../agents/terminal";

/**
 * What the person has set for a ticket's next start and not started yet. It
 * lives beside the ticket, so the box over Details and the one over a
 * document agree, and leaving the ticket loses nothing.
 */
export interface StartDraft {
  readonly note: string;
  readonly choice?: LaunchChoice;
  readonly macId?: string;
  readonly host?: ChosenRunHost;
  /** One of several linked chat devices, when no Board Macs are shared. */
  readonly chatEnvironmentId?: string;
  /** `run`, `ticket`, or the one stage it was chosen for (`stage:…`). */
  readonly scope?: string;
  /** The full box was asked for while an agent is working. */
  readonly expanded?: boolean;
  /** A start is on its way. */
  readonly starting?: "run" | "chat";
}

export const EMPTY_DRAFT: StartDraft = { note: "" };

const store = createApolloStore<Record<string, StartDraft>>("agent-start-drafts", () => ({}));

export function useStartDraft(issueId: string): StartDraft {
  return store((drafts) => drafts[issueId]) ?? EMPTY_DRAFT;
}

export function readStartDraft(issueId: string): StartDraft {
  return store.getState()[issueId] ?? EMPTY_DRAFT;
}

/** Set some fields; one given as `undefined` is dropped. */
export function editStartDraft(issueId: string, change: Partial<StartDraft>): void {
  const next = Object.fromEntries(
    Object.entries({ ...readStartDraft(issueId), ...change }).filter(([, value]) => value !== undefined),
  ) as unknown as StartDraft;
  store.setState({ [issueId]: next });
}

export function clearStartDraft(issueId: string): void {
  store.setState(({ [issueId]: _done, ...others }) => others, true);
}
