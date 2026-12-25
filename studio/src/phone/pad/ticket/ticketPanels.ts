/** The sheets of this part. Each has `part: "ticket"` and a `name`. */
export type TicketPanel = { readonly part: "ticket"; readonly ticketId: string } & (
  /** `mode` is what is chosen when it opens. */
  | { readonly name: "start"; readonly mode?: "group" }
  | { readonly name: "actions" | "type" | "parent" | "delete" | "sub-ticket" | "blocker" }
  | { readonly name: "cancel-finding"; readonly findingId: string; readonly findingKey: string }
  | { readonly name: "resume"; readonly runId: string; readonly agent: string }
);
