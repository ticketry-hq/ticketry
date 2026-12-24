/**
 * What a person can start an agent with, and what they picked. Rust reads the
 * accounts and models from each Mac's own T3 Code; the page never guesses one.
 */

export interface LaunchEffort {
  readonly id: string;
  readonly label: string;
}

export interface LaunchModelOption {
  readonly slug: string;
  readonly name: string;
  readonly aliases: readonly string[];
  readonly isDefault: boolean;
  readonly isHidden: boolean;
  readonly efforts: readonly LaunchEffort[];
  readonly defaultEffort: string | null;
}

export interface LaunchAccountOption {
  readonly id: string;
  /** Ticketry's slug: `claude`, `codex` or `agy`. */
  readonly provider: string;
  readonly name: string;
  readonly enabled: boolean;
  readonly signedIn: boolean;
  readonly models: readonly LaunchModelOption[];
}

/** This Mac's own T3 Code, the other Mac's T3 Code, or Ticketry there. */
export type SilentApp = "thisMac" | "t3Code" | "ticketry";

export interface MacLaunchOptions {
  /** Null on a Mac that shares no Board. */
  readonly macId: string | null;
  readonly name: string;
  readonly isLocal: boolean;
  /** False when that Mac did not answer; `unanswered` says which app was silent. */
  readonly reachable: boolean;
  readonly unanswered?: SilentApp | null;
  readonly acceptsLaunches: boolean;
  readonly accounts: readonly LaunchAccountOption[];
}

export interface FavoriteLaunchModel {
  readonly provider: string;
  readonly model: string;
}

export interface LaunchOptions {
  /** This Mac first. */
  readonly macs: readonly MacLaunchOptions[];
  /** Starred in T3 Code, used until the person stars one here. */
  readonly favorites: readonly FavoriteLaunchModel[];
}

export interface LaunchChoice {
  readonly provider: string;
  /** Two Macs give one account different ids, so the name travels too. */
  readonly account?: { readonly id?: string; readonly name: string };
  readonly model: string;
  readonly reasoning?: string;
}

/** What one start carries beyond the stage's own configuration. */
export interface LaunchPick {
  readonly choice?: LaunchChoice;
  readonly note?: string;
  /** An agent on the ticket without the stage's instructions. */
  readonly justChat?: boolean;
}

/** An automatic start held because its model or Mac cannot be used. */
export interface WaitingLaunch {
  readonly stateId: string;
  readonly code: string;
  readonly message: string;
}

export interface LaunchOptionsRuntime {
  read(): Promise<LaunchOptions>;
  waiting(issueId: string): Promise<WaitingLaunch | null>;
}

/** The pick's fields that were set, for a command that refuses unknown ones. */
export function launchPickFields(pick: LaunchPick | undefined): LaunchPick {
  return {
    ...(pick?.choice ? { choice: pick.choice } : {}),
    ...(pick?.note ? { note: pick.note } : {}),
    ...(pick?.justChat ? { justChat: true } : {}),
  };
}
