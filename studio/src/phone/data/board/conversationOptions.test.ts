import { expect, it } from "vitest";

import type { PhoneCatalog } from "./phoneCatalog";
import { conversationOptions } from "./conversationOptions";

const catalog = (agents: PhoneCatalog["agents"]) => ({
  agents,
  moduleById: new Map([
    ["linked", { id: "linked", name: "Recipes", folderLinked: true }],
    ["bare", { id: "bare", name: "Timers", folderLinked: false }],
  ]),
}) as unknown as PhoneCatalog;

it("offers only the agents that are turned on", () => {
  expect(conversationOptions(catalog(["codex"]), "linked")).toEqual({ blocked: null, agents: ["codex"] });
});

it.each([
  ["bare", ["claude"] as const, /^Timers has no folder on your Mac\./],
  ["linked", [] as const, /^No agent is turned on\./],
  ["gone", ["claude"] as const, /no longer in Ticketry/],
])("says why nothing can start: %s", (moduleId, agents, reason) => {
  expect(conversationOptions(catalog(agents), moduleId).blocked).toMatch(reason);
});
