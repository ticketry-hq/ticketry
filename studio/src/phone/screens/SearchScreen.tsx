import { useEffect, useMemo, useRef } from "react";

import { useRemembered } from "../navigation/screenMemory";
import { CappedList } from "../parts/CappedList";
import { BackIcon } from "../parts/icons";
import { usePhoneShell } from "../parts/phoneShellContext";
import { Screen } from "../parts/Screen";
import { searchTickets } from "../parts/ticketSearch";
import { TicketRow } from "../parts/TicketRow";
import { ToastPlace } from "../parts/toast";
import { EMPTY_IDEA } from "../parts/unsentText";

/** Remembered, so Back from a result returns to the same hits. */
export const SEARCH_QUERY = "search-query";

export function SearchScreen() {
  const { board, locked, unsent, back, showSheet } = usePhoneShell();
  const [query, setQuery] = useRemembered(SEARCH_QUERY, "");
  const input = useRef<HTMLInputElement>(null);
  const result = useMemo(() => searchTickets(board.tickets, query), [board.tickets, query]);
  const words = query.trim();

  // Only a fresh search opens the keyboard; coming back to the hits must not cover them.
  useEffect(() => {
    if (!input.current?.value) input.current?.focus({ preventScroll: true });
  }, []);

  // A kept draft is the person's; it is finished first, not written over.
  const draftKept = !!unsent.read().idea.name.trim();
  const saveAsIdea = () => {
    if (!draftKept) unsent.update(() => ({ idea: { ...EMPTY_IDEA, name: words } }));
    showSheet({ kind: "idea" });
  };

  return (
    <>
      <header className="head">
        <button type="button" className="icon" aria-label="Back" onClick={back}>
          <BackIcon />
        </button>
        <h1 className="title">Search</h1>
      </header>
      <div className="find">
        <input
          ref={input}
          type="text"
          value={query}
          aria-label="Search all tickets"
          placeholder="Title or number"
          autoComplete="off"
          autoCorrect="off"
          autoCapitalize="none"
          spellCheck={false}
          enterKeyHint="search"
          onChange={(event) => setQuery(event.target.value)}
        />
      </div>
      <Screen place={`search:${words}`}>
        {(result.similarOnly || !result.tickets.length) && (
          <>
            <p className="p">{words ? `No tickets match “${words}”.` : "No tickets yet."}</p>
            {words && (
              <button type="button" className="btn sec" disabled={locked} onClick={saveAsIdea}>
                {draftKept ? "Finish your kept idea first" : "Save it as a new idea"}
              </button>
            )}
          </>
        )}
        {result.similarOnly && (
          <div className="h">
            <span>Similar</span>
            <span className="mut">{result.tickets.length}</span>
          </div>
        )}
        <CappedList
          key={words}
          id={`search:${words}`}
          items={result.tickets}
          row={(ticket) => <TicketRow ticket={ticket} showModule />}
        />
      </Screen>
      <ToastPlace at="dock" />
    </>
  );
}
