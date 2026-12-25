/** Invented conversations: chats that belong to a module and to no ticket. */
import { onlyRun, type PhoneConversation, type PhoneRun, type RunLabel } from "../data/phoneData";
import type { RunConversation } from "../link/runConversation";
import { DEMO_CHATS, entries } from "./demoChats";
import type { DemoMac } from "./demoMac";

export interface DemoConversationChange
  extends Partial<Pick<PhoneConversation, "moduleId" | "ended" | "outsideActivity">>,
    Partial<Pick<PhoneRun, "agent" | "otherMac">> {}

export function demoConversation(
  id: string,
  title: string,
  label: RunLabel,
  minutes: number,
  { moduleId = "re", ended = null, outsideActivity = false, agent = "claude", otherMac = null }:
    DemoConversationChange = {},
): PhoneConversation {
  const since = new Date(Date.now() - minutes * 60_000 - 5_000).toISOString();
  return {
    id,
    title,
    moduleId,
    ended,
    outsideActivity,
    run: onlyRun({ id, ticketId: null, agent, label, since, otherMac, chat: true }),
  };
}

/** The same chat, begun with the person's own words instead of a ticket's prompt. */
const begunWith = (text: string, chat: RunConversation): RunConversation => ({
  ...chat,
  truncated: false,
  // A ticket's chat may be waiting with the same invented request.
  request: chat.request && { ...chat.request, id: `${chat.request.id}-talk` },
  entries: [
    ...entries("first", [["person", text]]),
    ...chat.entries.filter(({ kind }) => kind !== "person"),
  ],
});

/** Conversations of three modules, in every state one can be in. */
export function arrangeConversations(mac: DemoMac): void {
  mac.change({
    conversations: [
      demoConversation("c-plan", "Plan a week of dinners", "working", 4),
      demoConversation("c-units", "Cups or grams by default?", "question", 3, { agent: "codex" }),
      demoConversation("c-photo", "Why are photos sideways?", "permission", 14, { moduleId: "ph" }),
      demoConversation("c-import", "Untitled conversation", "failed", 25, { moduleId: "sh" }),
      demoConversation("c-away", "Untitled conversation", "working", 31, { moduleId: "sh", otherMac: "MacBook Pro" }),
      demoConversation("c-names", "Names for the tips page", "result", 90, {
        moduleId: "ph", ended: "ended", outsideActivity: true,
      }),
      demoConversation("c-crash", "Look into the import crash", "result", 200, { ended: "lost", agent: "codex" }),
      demoConversation("c-merge", "Merge two shopping lists", "result", 400, { moduleId: "sh", ended: "failed" }),
    ],
  });
  mac.setChat("c-plan", begunWith("Plan five dinners that share one shopping list.", DEMO_CHATS.working()));
  mac.setChat("c-units", begunWith("Should recipes start in cups or in grams?", DEMO_CHATS.question()));
  mac.setChat("c-photo", begunWith("Some photos lie on their side. Why?", DEMO_CHATS.permission()));
  mac.setChat("c-import", begunWith("Try the import once more.", {
    ...DEMO_CHATS.failed(),
    entries: entries("c-import", [
      ["activity", "Read IMPORT.md"],
      ["error", "Claude was overloaded and did not finish this step."],
    ]),
  }));
  mac.setChat("c-names", begunWith("Find three names for the photo tips page.", {
    ...DEMO_CHATS.result(),
    entries: entries("c-names", [["agent", "**Plate by the window**, **Better food photos** or **Light and plates**."]]),
  }));
  mac.setChat("c-crash", begunWith("Find out why imports crash.", { ...DEMO_CHATS.result(), entries: [] }));
}
