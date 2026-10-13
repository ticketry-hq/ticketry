import type { LaunchDefaultPickerValue } from "../LaunchDefaultPicker";

export function withCodexProfileAdded(
  current: string[],
  newProfile: string,
): string[] {
  return [...new Set([...current, newProfile.trim()])].sort();
}

export function withCodexProfileRemoved(
  current: string[],
  profile: string,
): string[] {
  return current.filter((value) => value !== profile);
}

/** A launch default naming a removed profile falls back to no profile. */
export function launchDefaultWithoutProfile(
  launchDefault: LaunchDefaultPickerValue,
  profile: string,
): LaunchDefaultPickerValue {
  return launchDefault.profile === profile
    ? { ...launchDefault, profile: "" }
    : launchDefault;
}
