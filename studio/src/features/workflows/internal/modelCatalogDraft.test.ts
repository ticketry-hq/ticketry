import { describe, expect, it } from "vitest";
import type { ProviderCatalog } from "../../../shared/api/types";
import {
  catalogFromDraft,
  countOutstandingCatalogChanges,
  launchDefaultFromCatalog,
} from "./modelCatalogDraft";

const saved: ProviderCatalog = {
  activated_providers: ["claude", "codex"],
  codex_profiles: ["fast", "deep"],
  global_default: {
    provider: "codex",
    profile: "fast",
    model: "gpt-5",
    reasoning: "high",
  },
};

describe("model catalog draft", () => {
  it("hydrates the launch default picker from a saved catalog", () => {
    expect(launchDefaultFromCatalog(saved)).toEqual({
      provider: "codex",
      profile: "fast",
      model: "gpt-5",
      reasoning: "high",
    });
    expect(launchDefaultFromCatalog({ ...saved, global_default: null })).toEqual({
      provider: "",
      profile: "",
      model: "",
      reasoning: "",
    });
  });

  it("maps the draft to a catalog in provider order with trimmed, nullable fields", () => {
    expect(
      catalogFromDraft(
        ["gemini", "claude"],
        { provider: " claude ", profile: "  ", model: " opus ", reasoning: "" },
        ["deep"],
      ),
    ).toEqual({
      activated_providers: ["claude", "gemini"],
      codex_profiles: ["deep"],
      global_default: {
        provider: "claude",
        profile: null,
        model: "opus",
        reasoning: null,
      },
    });
    expect(
      catalogFromDraft(
        ["codex"],
        { provider: " ", profile: "fast", model: "", reasoning: "" },
        [],
      ).global_default,
    ).toBeNull();
  });

  it("counts each changed provider, the profile list and each default field", () => {
    expect(countOutstandingCatalogChanges(null, saved)).toBe(0);
    expect(countOutstandingCatalogChanges(saved, saved)).toBe(0);
    expect(
      countOutstandingCatalogChanges(saved, {
        activated_providers: ["claude", "gemini"],
        codex_profiles: ["deep"],
        global_default: {
          provider: "claude",
          profile: null,
          model: "opus",
          reasoning: "high",
        },
      }),
    ).toBe(6);
  });
});
