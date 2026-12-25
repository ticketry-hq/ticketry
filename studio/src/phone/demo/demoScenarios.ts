import type { Place } from "../navigation/navigationStack";
import { DEMO_CHATS } from "./demoChats";
import { arrangeConversations, demoConversation } from "./demoConversations";
import type { DemoMac } from "./demoMac";
import { demoId, manyTickets } from "./demoTickets";
import { CHANGES_SCENARIOS } from "./pad/changesScenarios";
import { DOCUMENTS_SCENARIOS } from "./pad/documentsScenarios";
import { SHELL_SCENARIOS } from "./pad/shellScenarios";
import { TICKET_SCENARIOS } from "./pad/ticketScenarios";
import { WORKFLOW_SCENARIOS } from "./pad/workflowScenarios";

export interface DemoScenario {
  /** Puts the demo Mac in this situation. */
  readonly arrange?: (mac: DemoMac) => void;
  readonly at?: Place;
  /** Buttons to press after opening, by accessible name. */
  readonly press?: readonly string[];
}

/** One live ticket for each state an agent can be in. */
export function arrangeUsual(mac: DemoMac): void {
  mac.setChat(mac.setRun(949, "question", 6), DEMO_CHATS.question());
  mac.setChat(mac.setRun(951, "working", 12), DEMO_CHATS.working());
  mac.setChat(mac.setRun(806, "result", 2), DEMO_CHATS.result());
  mac.setChat(mac.setRun(720, "permission", 1), DEMO_CHATS.permission());
  mac.setChat(mac.setRun(721, "failed", 9, { agent: "codex" }), DEMO_CHATS.failed());
}

const home = (moduleId: string | null = null): Place => ({ screen: "home", moduleId });
const ticket = (number: number): Place => ({ screen: "ticket", ticketId: demoId(number) });
const agent = (number: number): Place => ({ screen: "agent", ticketId: demoId(number) });

const conversation = (runId: string): Place => ({ screen: "conversation", runId });
/** Opened in a conversation, with those of every module on the board. */
const inConversation = (runId: string, ...press: string[]): DemoScenario => ({
  at: conversation(runId), arrange: arrangeConversations, press,
});

/** A Mac that went quiet this morning. */
function goOffline(mac: DemoMac): void {
  const since = new Date();
  since.setHours(9, 38, 0, 0);
  mac.change({ connection: { state: "offline", since: since.toISOString() } });
}

/** Names as long as real ones get, and one word that cannot wrap. */
function giveLongNames(mac: DemoMac): void {
  const { tickets, modules } = mac.read();
  const long: Record<string, string> = {
    "TKT-951": "Share the steps that reopen a cookbook between the picker, the list and the first screen without changing what any of them shows",
    "TKT-716": "Use_app/src/screens/cookbook-tabs/internal/useReopenCookbookSelection.ts_everywhere",
  };
  mac.change({
    tickets: tickets.map((one) => ({ ...one, name: long[one.key] ?? one.name })),
    modules: modules.map((one) =>
      one.id === "sh" ? { ...one, name: "Shopping: every list, shop and aisle in one place" } : one,
    ),
  });
}

/** Scenarios that show the pairing screen instead of a board. */
export const PAIRING_SCENARIOS = ["pair", "removed"] as const;

export const DEMO_SCENARIOS = {
  home: {},
  module: { at: home("re") },
  add: { press: ["Add or search"] },
  search: { at: { screen: "search" } },
  ticket: { at: ticket(949) },
  start: { at: ticket(803), press: ["Start…"] },
  explore: { at: home("re"), press: ["Start TKT-716"] },
  blocked: { at: ticket(805), press: ["Start…"] },
  group: { at: home("sh"), press: ["Start TKT-801"] },
  idea: { at: home("re"), press: ["Add or search", "New idea"] },
  move: { at: ticket(716), press: ["Move from Ideas"] },
  working: { at: agent(951) },
  stop: { at: agent(951), press: ["Stop agent"] },
  question: { at: agent(949) },
  questions: {
    at: agent(949),
    arrange: (mac) => mac.setChat("run-949", DEMO_CHATS.questions()),
  },
  closed: { at: agent(949), arrange: (mac) => mac.setChat("run-949", DEMO_CHATS.closed()) },
  permission: { at: agent(720) },
  failed: { at: agent(721) },
  result: { at: agent(806) },
  starting: {
    at: agent(716),
    arrange: (mac) =>
      mac.setChat(mac.setRun(716, "starting", 0), { ...DEMO_CHATS.working(), entries: [] }),
  },
  "other-mac": {
    at: agent(915),
    arrange: (mac) => mac.setRun(915, "working", 34, { otherMac: "MacBook Pro" }),
  },
  terminal: { at: agent(804), arrange: (mac) => mac.setRun(804, "working", 21, { chat: false }) },
  "send-fails": {
    at: agent(951),
    arrange: (mac) => mac.failNext("reply", "Your Mac did not answer."),
  },
  "start-fails": {
    at: ticket(803),
    press: ["Start…"],
    arrange: (mac) => mac.failNext("start", "Chat is not running on your Mac."),
  },
  "no-folder": { at: home("ti"), press: ["Start TKT-640"] },
  conversations: { arrange: arrangeConversations },
  "module-conversations": { at: home("re"), arrange: arrangeConversations },
  "new-conversation": { at: home("re"), press: ["Add or search", "New conversation"] },
  "conversation-no-folder": { at: home("ti"), press: ["New conversation"] },
  "conversation-fails": {
    at: home("re"),
    press: ["New conversation"],
    arrange: (mac) => mac.failNext("startConversation", "Chat is not running on your Mac."),
  },
  conversation: inConversation("c-plan"),
  "conversation-starting": {
    at: conversation("c-new"),
    arrange: (mac) => {
      mac.change({ conversations: [demoConversation("c-new", "Untitled conversation", "starting", 0)] });
      mac.setChat("c-new", { ...DEMO_CHATS.working(), entries: [] });
    },
  },
  "conversation-question": inConversation("c-units"),
  "conversation-permission": inConversation("c-photo"),
  "conversation-failed": inConversation("c-import"),
  "conversation-ended": inConversation("c-names"),
  "conversation-lost": inConversation("c-crash"),
  "conversation-other-mac": inConversation("c-away"),
  "conversation-actions": inConversation("c-plan", "More actions"),
  "conversation-rename": inConversation("c-plan", "More actions", "Rename…"),
  "conversation-stop": inConversation("c-plan", "More actions", "Stop agent…"),
  "conversation-close": inConversation("c-plan", "More actions", "Close chat…"),
  "conversation-close-ended": inConversation("c-names", "More actions", "Close chat…"),
  "conversation-gone": { at: conversation("c-gone") },
  "offline-conversations": {
    arrange: (mac) => {
      arrangeConversations(mac);
      goOffline(mac);
    },
  },
  offline: { arrange: goOffline },
  "offline-agent": { at: agent(951), arrange: goOffline },
  "first-load": { arrange: (mac) => mac.change({ boardProblem: "loading" }) },
  "load-failed": { arrange: (mac) => mac.change({ boardProblem: "failed" }) },
  "needs-update": { arrange: (mac) => mac.change({ connection: { state: "needs_update" } }) },
  long: { at: home("re"), arrange: giveLongNames },
  ...SHELL_SCENARIOS,
  ...TICKET_SCENARIOS,
  ...DOCUMENTS_SCENARIOS,
  ...CHANGES_SCENARIOS,
  ...WORKFLOW_SCENARIOS,
  many: { arrange: (mac) => mac.change(manyTickets()), at: home("re") },
} satisfies Record<string, DemoScenario>;

export type DemoScenarioName =
  | keyof typeof DEMO_SCENARIOS
  | (typeof PAIRING_SCENARIOS)[number];

export const DEMO_SCENARIO_NAMES = [
  ...Object.keys(DEMO_SCENARIOS),
  ...PAIRING_SCENARIOS,
] as readonly DemoScenarioName[];
