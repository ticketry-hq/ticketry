import type { LaunchAccountOption, LaunchModelOption, LaunchOptions } from "../runtime/launchOptions";

/** Test data: a MacBook with two Claude accounts and a mini with one. */
export function model(slug: string, name: string, over: Partial<LaunchModelOption> = {}): LaunchModelOption {
  return {
    slug, name, aliases: [], isDefault: false, isHidden: false,
    efforts: [{ id: "medium", label: "Medium" }, { id: "high", label: "High" }, { id: "max", label: "Max" }],
    defaultEffort: "medium",
    ...over,
  };
}

const opus = model("claude-opus-5-6", "Opus 5.6", { aliases: ["opus"], isDefault: true });
const older = model("claude-opus-5-5", "Opus 5.5");
const fable = model("claude-fable-5-2", "Fable 5.2", { aliases: ["fable"] });

export function account(
  id: string, provider: string, name: string, models: readonly LaunchModelOption[], over: Partial<LaunchAccountOption> = {},
): LaunchAccountOption {
  return { id, provider, name, enabled: true, signedIn: true, models, ...over };
}

export const macBookAccounts = [
  account("claude_2", "claude", "Team", [opus, older, fable]),
  account("claude_eds", "claude", "EDS", [opus, fable]),
  account("codex", "codex", "Codex", [model("gpt-6.3-astra", "GPT-6.3 Astra", { isDefault: true })]),
  account("antigravity", "agy", "Antigravity", [
    model("claude-opus-5-5", "Opus 5.5", { efforts: [{ id: "high", label: "High" }] }),
  ]),
];

/** The mini names its Team account by another id and has no EDS. */
export const miniAccounts = [
  account("claude_team", "claude", "team", [opus, older]),
  account("codex", "codex", "Codex", [model("gpt-6.3-astra", "GPT-6.3 Astra", { isDefault: true })], { signedIn: false }),
  account("antigravity", "agy", "Antigravity", [model("claude-fable-5-2", "Fable 5.2")]),
];

export const launchOptions: LaunchOptions = {
  macs: [
    { macId: "book", name: "MacBook Pro", isLocal: true, reachable: true, acceptsLaunches: true, accounts: macBookAccounts },
    { macId: "mini", name: "Mac mini", isLocal: false, reachable: true, acceptsLaunches: true, accounts: miniAccounts },
  ],
  favorites: [{ provider: "claude", model: "claude-opus-5-5" }],
};
