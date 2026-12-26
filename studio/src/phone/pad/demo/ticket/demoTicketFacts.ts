import type { Finding, HistoryLine } from "../../data/ticket/ticketData";

const ago = (hours: number) => new Date(Date.now() - hours * 3_600_000).toISOString();

/** Where in the made-up recipe app each finding points, by ticket key. */
export const DEMO_PLACES: Readonly<Record<string, Finding["location"]>> = {
  "TKT-951": { path: "src/screens/cookbook-tabs/useReopenCookbook.ts", lineStart: 12, lineEnd: 31 },
  "TKT-953": { path: "src/screens/cookbook-tabs/CookbookPicker.tsx", lineStart: 88, lineEnd: 90 },
};

export const DEMO_HISTORY = (): readonly HistoryLine[] => [
  { id: "h4", at: ago(2), text: "Moved from Implement to Review", by: "Studio Mac" },
  { id: "h3", at: ago(26), text: "Moved from Tickets to Implement", by: "Sam on Studio Mac" },
  { id: "h2", at: ago(50), text: "Moved from Spec to Tickets", by: "Sam on Studio Mac" },
  { id: "h1", at: ago(74), text: "Moved from Ideas to Spec", by: "Sam on Studio Mac" },
];
