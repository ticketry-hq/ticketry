import { fuzzyMatches } from "../../features/work-items/selectors/fuzzyMatch";
import type { PhoneTicket } from "../data/phoneData";

export interface SearchResult {
  /** Best match first, board order among equals. */
  readonly tickets: readonly PhoneTicket[];
  /** True when nothing holds the words themselves, only their letters in order. */
  readonly similarOnly: boolean;
}

/** Lower is better; null is no match. */
function rank(ticket: PhoneTicket, query: string, words: readonly string[]): number | null {
  const key = ticket.key.toLowerCase();
  if (key === query || key.slice(key.lastIndexOf("-") + 1) === query) return 0;
  const name = ticket.name.toLowerCase();
  if (name.includes(query)) return 1;
  return words.every((word) => name.includes(word) || key.includes(word)) ? 2 : null;
}

/** An empty query lists everything. */
export function searchTickets(tickets: readonly PhoneTicket[], rawQuery: string): SearchResult {
  const query = rawQuery.trim().toLowerCase();
  if (!query) return { tickets, similarOnly: false };
  const words = query.split(/\s+/);
  const ranked: PhoneTicket[][] = [[], [], []];
  for (const ticket of tickets) {
    const at = rank(ticket, query, words);
    if (at !== null) ranked[at].push(ticket);
  }
  const matches = ranked.flat();
  if (matches.length || query.length < 3) return { tickets: matches, similarOnly: false };
  const similar = tickets.filter((ticket) =>
    fuzzyMatches(`${ticket.key} ${ticket.name}`.toLowerCase(), query),
  );
  return { tickets: similar, similarOnly: similar.length > 0 };
}
