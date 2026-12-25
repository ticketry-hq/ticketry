import type { DemoMac } from "../demoMac";
import type { DemoScenario } from "../demoScenarios";
import { demoId } from "../demoTickets";

const details = { screen: "ticket", ticketId: demoId(915) } as const;
const opened = (documentId: string) => ({ ...details, documentId });

const when = (situation: string) => (mac: DemoMac) => {
  mac.situation.documents = situation;
};
const away = (mac: DemoMac) =>
  mac.change({ connection: { state: "offline", since: new Date(Date.now() - 40 * 60_000).toISOString() } });

export const DOCUMENTS_SCENARIOS = {
  documents: { at: details },
  "documents-unreadable": { at: details, arrange: when("unreadable") },
  document: { at: opened("doc-spec") },
  design: { at: opened("doc-design") },
  "document-edit": { at: opened("doc-notes"), press: ["Edit"] },
  /** Someone at the Mac saves the file first. */
  "document-changed": { at: opened("doc-notes"), press: ["Edit"], arrange: when("changed") },
  "document-refused": { at: opened("doc-notes"), press: ["Edit"], arrange: when("refused") },
  "document-deleted": { at: opened("doc-that-was") },
  /** Nothing was read before the Mac went away. */
  "document-offline": {
    at: opened("doc-spec"),
    arrange: (mac) => {
      when("unread")(mac);
      away(mac);
    },
  },
  "documents-away": { at: details, arrange: away },
  attachment: { at: details, press: ["sketch.svg\n47 KB"] },
  "attachment-text": { at: details, press: ["shopping-list.txt\n1.2 KB"] },
  "attachment-remove": { at: details, press: ["Remove sketch.svg…"] },
} satisfies Record<string, DemoScenario>;
