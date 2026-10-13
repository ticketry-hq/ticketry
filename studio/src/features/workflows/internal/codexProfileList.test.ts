import { describe, expect, it } from "vitest";
import {
  launchDefaultWithoutProfile,
  withCodexProfileAdded,
  withCodexProfileRemoved,
} from "./codexProfileList";

describe("Codex profile list", () => {
  it("adds a trimmed profile without duplicates, sorted", () => {
    expect(withCodexProfileAdded(["fast", "deep"], "  bulk ")).toEqual([
      "bulk",
      "deep",
      "fast",
    ]);
    expect(withCodexProfileAdded(["deep", "fast"], " fast")).toEqual(["deep", "fast"]);
  });

  it("removes a profile", () => {
    expect(withCodexProfileRemoved(["deep", "fast"], "deep")).toEqual(["fast"]);
  });

  it("clears the launch default's profile only when that profile is removed", () => {
    const launchDefault = {
      provider: "codex",
      profile: "fast",
      model: "gpt-5",
      reasoning: "high",
    };
    expect(launchDefaultWithoutProfile(launchDefault, "fast")).toEqual({
      ...launchDefault,
      profile: "",
    });
    expect(launchDefaultWithoutProfile(launchDefault, "deep")).toBe(launchDefault);
  });
});
