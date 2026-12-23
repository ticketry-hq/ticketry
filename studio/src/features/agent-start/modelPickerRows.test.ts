import { describe, expect, it } from "vitest";
import { effortDisplayName, modelDisplayName } from "./modelNames";
import { accountBadge, FAVOURITES, openingTab, pickerRows } from "./modelPickerRows";
import { account, macBookAccounts, model } from "../../test/startOptionsFixture";

const names = (rows: ReturnType<typeof pickerRows>) => rows.map((row) => `${row.model.name}/${row.account.name}`);
const favorites = [{ provider: "claude", model: "claude-opus-5-5" }];

describe("pickerRows", () => {
  it("shows one account's models, or the starred ones across accounts", () => {
    expect(names(pickerRows(macBookAccounts, favorites, "claude:claude_eds", ""))).toEqual(["Opus 5.6/EDS", "Fable 5.2/EDS"]);
    expect(names(pickerRows(macBookAccounts, favorites, FAVOURITES, ""))).toEqual(["Opus 5.5/Team"]);
  });

  it("searches every account by model or account name", () => {
    expect(names(pickerRows(macBookAccounts, [], "codex:codex", "opus eds"))).toEqual(["Opus 5.6/EDS"]);
    expect(names(pickerRows(macBookAccounts, [], "codex:codex", "ANTI"))).toEqual(["Opus 5.5/Antigravity"]);
    expect(pickerRows(macBookAccounts, [], "codex:codex", "nothing")).toEqual([]);
  });

  it("leaves out hidden models and accounts that cannot be used", () => {
    const accounts = [
      account("a", "claude", "Off", [model("x", "X")], { enabled: false }),
      account("b", "claude", "On", [model("y", "Y", { isHidden: true }), model("z", "Z")]),
    ];
    expect(names(pickerRows(accounts, [], FAVOURITES, "claude"))).toEqual(["Z/On"]);
    expect(openingTab(accounts, [])).toBe("claude:b");
  });

  it("opens on Favourites only when this Mac has one", () => {
    expect(openingTab(macBookAccounts, favorites)).toBe(FAVOURITES);
    expect(openingTab(macBookAccounts, [{ provider: "claude", model: "gone" }])).toBe("claude:claude_2");
  });

  it("marks accounts with a letter only where a provider has several", () => {
    expect(macBookAccounts.map((option) => accountBadge(macBookAccounts, option))).toEqual(["T", "E", null, null]);
  });
});

describe("model names", () => {
  it.each([
    ["claude-opus-5-5", "Opus 5.5"], ["gpt-6.3-astra", "GPT-6.3 Astra"], ["opus", "Opus"], ["claude-haiku-5", "Haiku 5"],
  ])("says %s as %s", (slug, name) => expect(modelDisplayName(slug)).toBe(name));

  it("says xhigh in words", () => expect(effortDisplayName("xhigh")).toBe("Extra high"));
});
