import { useId, useState } from "react";
import { skipToken, useQuery } from "@apollo/client/react";
import { WorkTrackerTicketHistoryDocument, type WorkTrackerTicketHistoryQuery } from "../generated/ticketHistory.documents";
import { compactWorktrackerId } from "../../../shared/api/generatedWorktracker";
import { studioApolloClient } from "../../../shared/apollo/client";

const PAGE_SIZE = 20;
const DESIGN_FILE_FIELD = "design_file:";
const ATTACHMENT_FIELD = "attachment:";
const FIELD_NAMES: Record<string, string> = { name: "Name", description: "Description", state: "State", state_id: "State" };
const formatDate = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });
const controlClass = "rounded px-1 text-sm text-text-secondary hover:text-text-primary focus-visible:outline focus-visible:outline-1 focus-visible:outline-focus-accent";
type HistoryEntry = WorkTrackerTicketHistoryQuery["history"]["nodes"][number];

function describeValue(value: unknown): string {
  if (value === "" || value == null) return "Empty";
  return typeof value === "string" ? value : JSON.stringify(value) ?? String(value);
}

function describeActor(macId: string | null | undefined, person: string | null | undefined) {
  return [person, macId].filter(Boolean).join(" · ");
}

type StateLabel = { id: string | null; name: string };

function valueLabel(field: string, value: unknown, states: readonly StateLabel[]): string {
  if (field.startsWith(DESIGN_FILE_FIELD)) return value == null ? "Removal" : "File version";
  if (field === "state_id" && typeof value === "string") {
    return states.find((state) => state.id && compactWorktrackerId(state.id) === compactWorktrackerId(value))?.name
      ?? "Removed state";
  }
  return describeValue(value);
}

function HistoryRow({ entry, states }: { entry: HistoryEntry; states: readonly StateLabel[] }) {
  const date = new Date(entry.occurredAt);
  const winner = describeActor(entry.winningMacName ?? entry.winningMacId, entry.winningPersonLabel);
  const loser = describeActor(entry.replacedMacName ?? entry.replacedMacId, entry.replacedPersonLabel);
  const kept = valueLabel(entry.field, entry.winningValue, states);
  const replaced = valueLabel(entry.field, entry.replacedValue, states);
  const attachment = entry.field.startsWith(ATTACHMENT_FIELD);
  const field = entry.field.startsWith(DESIGN_FILE_FIELD)
    ? entry.field.slice(DESIGN_FILE_FIELD.length)
    : attachment
      ? entry.field.slice(ATTACHMENT_FIELD.length)
      : FIELD_NAMES[entry.field] ?? entry.field.replace(/_/g, " ");

  return (
    <li className="border-b border-pane-border/60 px-3 py-2.5 last:border-b-0" data-testid="ticket-history-row">
      <p className="text-sm text-text-primary">
        {entry.kind === "state_move" ? (
          <>Moved from <strong>{replaced}</strong> to <strong>{kept}</strong>{winner ? ` on ${winner}` : ""}</>
        ) : entry.kind === "file_too_large" ? (
          <>{attachment ? "Attachment " : ""}<strong>{field}</strong> stayed {winner ? `on ${winner}` : "on its Mac"} because it exceeds 50 MB.</>
        ) : (
          <>{field} settled</>
        )}
      </p>
      {entry.kind === "settlement" && (
        <div className="mt-1 space-y-1 break-words text-sm text-text-secondary">
          <p>Kept <span className="whitespace-pre-wrap text-text-primary">{kept}</span>{winner ? ` from ${winner}` : ""}</p>
          <p>Replaced <span className="whitespace-pre-wrap text-text-primary">{replaced}</span>{loser ? ` from ${loser}` : ""}</p>
        </div>
      )}
      {Number.isFinite(date.getTime()) && (
        <time className="mt-1 block text-xs text-text-muted" dateTime={entry.occurredAt}>
          {formatDate.format(date)}
        </time>
      )}
    </li>
  );
}

export function TicketHistory({ issueId, states }: { issueId: string; states: readonly StateLabel[] }) {
  const [expanded, setExpanded] = useState(false);
  const [limit, setLimit] = useState(PAGE_SIZE);
  const panelId = useId();
  const buttonId = useId();
  const query = useQuery(WorkTrackerTicketHistoryDocument, expanded ? {
    client: studioApolloClient(),
    variables: { issueId: compactWorktrackerId(issueId), limit },
    fetchPolicy: "cache-and-network",
    context: { queryDeduplication: false },
    notifyOnNetworkStatusChange: true,
  } : skipToken);
  const history = (query.data ?? query.previousData)?.history;
  const hasOlder = history?.pageInfo.hasNextPage ?? false;

  return (
    <section className="mt-8" aria-label="Ticket history">
      <h3>
        <button
          aria-controls={panelId}
          aria-expanded={expanded}
          className={controlClass}
          id={buttonId}
          onClick={() => setExpanded((value) => !value)}
          type="button"
        >
          <span aria-hidden="true">{expanded ? "▾" : "▸"}</span> History
        </button>
      </h3>
      <div className="mt-2 border border-pane-border" id={panelId} hidden={!expanded}>
        {query.loading && !history && <p className="px-3 py-2 text-sm text-text-muted" role="status">Loading history…</p>}
        {query.error && (
          <div className="flex flex-wrap items-center gap-2 px-3 py-2 text-sm">
            <p role="alert">Couldn’t load history.</p>
            <button
              className={controlClass}
              aria-disabled={query.loading}
              onClick={() => { if (!query.loading) void query.refetch().catch(() => {}); }}
              type="button"
            >
              {query.loading ? "Retrying…" : "Try again"}
            </button>
          </div>
        )}
        {history && history.nodes.length === 0 && <p className="px-3 py-2 text-sm text-text-muted">No history yet.</p>}
        {history && history.nodes.length > 0 && (
          <ol aria-labelledby={buttonId} data-testid="ticket-history">
            {history.nodes.map((entry) => <HistoryRow key={entry.id} entry={entry} states={states} />)}
          </ol>
        )}
        {history && (hasOlder || limit > PAGE_SIZE) && (
          <div className="border-t border-pane-border px-3 py-2">
            <button
              className={controlClass}
              type="button"
              aria-disabled={query.loading || !hasOlder}
              onClick={() => { if (!query.loading && hasOlder) setLimit((value) => value + PAGE_SIZE); }}
            >
              {query.loading ? "Loading older history…" : hasOlder ? "Show older history" : "All history shown"}
            </button>
          </div>
        )}
      </div>
    </section>
  );
}
