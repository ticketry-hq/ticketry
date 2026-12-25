import type { ConversationOptions, PhoneModule } from "../phoneData";
import type { PhoneCatalog } from "./phoneCatalog";

/** Why no agent can work in this module, or null when it has a folder. */
export const folderProblem = (module: PhoneModule) =>
  module.folderLinked
    ? null
    : `${module.name} has no folder on your Mac. Link one in Ticketry on the Mac.`;

/** Why nothing can start anywhere, or null when an agent is turned on. */
export const agentProblem = (catalog: PhoneCatalog) =>
  catalog.agents.length > 0
    ? null
    : "No agent is turned on. Turn on Claude or Codex in Ticketry on the Mac.";

/** How a conversation can start in this module, or why none can. */
export function conversationOptions(catalog: PhoneCatalog, moduleId: string): ConversationOptions {
  const module = catalog.moduleById.get(moduleId);
  return {
    blocked: module
      ? folderProblem(module) ?? agentProblem(catalog)
      : "This module is no longer in Ticketry.",
    agents: catalog.agents,
  };
}
