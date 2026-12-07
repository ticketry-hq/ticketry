/** Where a new Conversation runs: a terminal, or a thread on the chat host. */
export type DefaultHost = "terminal" | "t3_thread";

export interface InstantLaunchSettings {
  initialPrompt: string;
  autoClose: boolean;
  defaultHost: DefaultHost;
}

export const DEFAULT_INSTANT_LAUNCH_SETTINGS: InstantLaunchSettings = {
  initialPrompt: "",
  autoClose: false,
  defaultHost: "terminal",
};

/**
 * A missing or malformed stored value reads as an empty prompt, no
 * auto-close and a terminal host. Rows saved before the default host existed
 * have no `default_host` and read terminal.
 */
export function decodeInstantLaunchSettings(value: unknown): InstantLaunchSettings {
  if (!value || typeof value !== "object") {
    return DEFAULT_INSTANT_LAUNCH_SETTINGS;
  }
  const candidate = value as {
    initial_prompt?: unknown;
    auto_close?: unknown;
    default_host?: unknown;
  };
  return {
    initialPrompt:
      typeof candidate.initial_prompt === "string"
        ? candidate.initial_prompt
        : "",
    autoClose:
      typeof candidate.auto_close === "boolean"
        ? candidate.auto_close
        : false,
    defaultHost: candidate.default_host === "t3_thread" ? "t3_thread" : "terminal",
  };
}
