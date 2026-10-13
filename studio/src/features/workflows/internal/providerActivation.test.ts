import { describe, expect, it } from "vitest";
import type { ProviderCapabilities } from "../../../shared/api/types";
import {
  activatedProviderCapabilities,
  providerDeactivationBlock,
  withProviderActivation,
} from "./providerActivation";

const capability = (agent: string): ProviderCapabilities => ({
  agent,
  accepts_model: true,
  accepts_any_model: false,
});

describe("provider activation", () => {
  it("blocks deactivating the launch default's provider", () => {
    expect(providerDeactivationBlock("codex", false, "codex")).toBe(
      "Repoint the launch default before deactivating codex.",
    );
    expect(providerDeactivationBlock("codex", true, "codex")).toBeNull();
    expect(providerDeactivationBlock("claude", false, "codex")).toBeNull();
  });

  it("activates once and deactivates a provider", () => {
    expect(withProviderActivation(["claude", "codex"], "claude", true)).toEqual([
      "codex",
      "claude",
    ]);
    expect(withProviderActivation(["claude", "codex"], "codex", false)).toEqual([
      "claude",
    ]);
  });

  it("offers only activated providers' capabilities, in provider order", () => {
    expect(
      activatedProviderCapabilities(
        ["gemini", "claude"],
        [capability("gemini"), capability("codex"), capability("claude")],
      ).map((entry) => entry.agent),
    ).toEqual(["claude", "gemini"]);
    expect(activatedProviderCapabilities(["codex"], [capability("claude")])).toEqual([]);
  });
});
