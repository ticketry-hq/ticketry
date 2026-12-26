import { onlyRun } from "../../data/phoneData";
import type { Place } from "../../navigation/navigationStack";
import { DEMO_CHATS } from "../demoChats";
import type { DemoMac } from "../demoMac";
import type { DemoScenario } from "../demoScenarios";
import { demoId } from "../demoTickets";

const ticket = (number: number): Place => ({ screen: "ticket", ticketId: demoId(number) });
const agent = (number: number, runId?: string): Place =>
  ({ screen: "agent", ticketId: demoId(number), ...(runId && { runId }) });

const hoursAgo = (hours: number) => new Date(Date.now() - hours * 3_600_000).toISOString();

/** Claude works on TKT-951, and Codex beside it has a question. */
export function arrangeSeveralChats(mac: DemoMac): void {
  mac.setChat(mac.addRun(951, "question", 3, { id: "run-951-codex", agent: "codex" }), DEMO_CHATS.question());
}

/** A chat and a terminal agent that are over. */
export function arrangeEarlierRuns(mac: DemoMac): void {
  const over = { ticketId: demoId(803), label: "result", otherMac: null } as const;
  mac.change({
    endedRuns: [
      onlyRun({ ...over, id: "old-chat", agent: "claude", chat: true, since: hoursAgo(3) }),
      onlyRun({ ...over, id: "old-terminal", agent: "codex", chat: false, since: hoursAgo(28) }),
    ],
  });
  mac.setChat("old-chat", DEMO_CHATS.result());
}

/** Someone types on the Mac a moment after the editor opened. */
function changeOnMacLater(mac: DemoMac): void {
  setTimeout(() => mac.change({
    tickets: mac.read().tickets.map((one) => one.id === demoId(803)
      ? { ...one, description: "Fall back to the last aisle when one is missing.\n\nAsk the shop first." }
      : one),
  }), 2_500);
}

export const TICKET_SCENARIOS = {
  "pad-ticket": { at: ticket(949) },
  "pad-describe": { at: ticket(803), press: ["Edit"] },
  "pad-describe-changed": { at: ticket(803), arrange: changeOnMacLater, press: ["Edit"] },
  "pad-actions": { at: ticket(949), press: ["Actions for TKT-949"] },
  "pad-delete": { at: ticket(716), press: ["Actions for TKT-716", "Delete…"] },
  "pad-refuses": {
    at: ticket(803),
    arrange: (mac) => { mac.situation.ticket = "refuses"; },
  },
  "pad-start": { at: ticket(803), press: ["Start…"] },
  "pad-start-idea": { at: ticket(716), press: ["Start…"] },
  "pad-start-saved": { at: ticket(915), press: ["Start…"] },
  "pad-chats": { at: agent(951), arrange: arrangeSeveralChats },
  "pad-another": { at: ticket(951), press: ["Start another chat…"] },
  "pad-earlier": { at: ticket(803), arrange: arrangeEarlierRuns },
  "pad-earlier-chat": { at: agent(803, "old-chat"), arrange: arrangeEarlierRuns },
} satisfies Record<string, DemoScenario>;
