export interface InstantLaunchSettings {
  initialPrompt: string;
  autoClose: boolean;
}

export const DEFAULT_INSTANT_LAUNCH_SETTINGS: InstantLaunchSettings = {
  initialPrompt: "",
  autoClose: false,
};

/** A missing or malformed stored value reads as an empty prompt and no auto-close. */
export function decodeInstantLaunchSettings(value: unknown): InstantLaunchSettings {
  if (!value || typeof value !== "object") {
    return DEFAULT_INSTANT_LAUNCH_SETTINGS;
  }
  const candidate = value as {
    initial_prompt?: unknown;
    auto_close?: unknown;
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
  };
}
