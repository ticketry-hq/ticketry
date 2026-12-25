import { useMemo, useRef, type RefObject } from "react";

import type { PhoneModule } from "../../data/phoneData";
import { useRemembered } from "../../navigation/screenMemory";
import {
  isFinishedState,
  isWaiting,
  listedConversations,
  stateGroups,
  type StateGroup,
} from "../../parts/boardSelectors";
import { CappedList } from "../../parts/CappedList";
import { CloseIcon, SearchIcon } from "../../parts/icons";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { searchTickets } from "../../parts/ticketSearch";
import { ModuleChangesRow } from "../changes/ModuleChangesRow";
import { StateGear } from "../workflow/StateGear";
import { ColumnGroup } from "./ColumnGroup";
import { ConversationColumnRow, TicketColumnRow } from "./ColumnRow";
import { ColumnScroll } from "./ColumnScroll";
import { IdeaBox } from "./IdeaBox";
import { moduleSearchKey } from "./moduleSearch";
import { StoryRow } from "./StoryRow";
import { waitingUnder } from "./storyWaits";
import { useFolded } from "./useFolded";

/** One module: a box for an idea, its conversations, then its Stories by state. */
export function ModuleColumn({
  module,
  search,
  searching,
  onSearching,
}: {
  module: PhoneModule;
  search: RefObject<HTMLInputElement>;
  searching: boolean;
  onSearching: (searching: boolean) => void;
}) {
  const [query, setQuery] = useRemembered(moduleSearchKey(module.id), "");
  const showSearch = searching || query !== "";
  const toggle = useRef<HTMLButtonElement>(null);
  const showOrClose = () => {
    setQuery("");
    onSearching(!showSearch);
    if (!showSearch) requestAnimationFrame(() => search.current?.focus());
  };
  return (
    <>
      <div className="column-top">
        {showSearch ? (
          <div className="idea-box">
            <input
              ref={search}
              type="text"
              aria-label={`Search ${module.name}`}
              placeholder="Title or number"
              autoComplete="off"
              autoCorrect="off"
              autoCapitalize="none"
              spellCheck={false}
              enterKeyHint="search"
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              onKeyDown={(event) => {
                if (event.key !== "Escape" || event.nativeEvent.isComposing) return;
                event.preventDefault();
                showOrClose();
                toggle.current?.focus();
              }}
            />
          </div>
        ) : (
          <IdeaBox module={module} />
        )}
        <button
          ref={toggle}
          type="button"
          className="icon"
          aria-label={showSearch ? "Close search" : "Search this module"}
          onClick={showOrClose}
        >
          {showSearch ? <CloseIcon /> : <SearchIcon />}
        </button>
      </div>
      <ColumnScroll id={query ? `${module.id}:${query}` : module.id}>
        {!module.folderLinked && (
          <p className="column-note warn">No folder linked. Link one on your Mac to start work here.</p>
        )}
        {query.trim() ? (
          <Hits module={module} query={query} />
        ) : (
          <>
            <Conversations module={module} />
            <Stories module={module} />
            <ModuleChangesRow module={module} />
          </>
        )}
      </ColumnScroll>
    </>
  );
}

function Hits({ module, query }: { module: PhoneModule; query: string }) {
  const { board } = usePhoneShell();
  const { tickets, similarOnly } = useMemo(
    () => searchTickets(board.tickets.filter(({ moduleId }) => moduleId === module.id), query),
    [board.tickets, module.id, query],
  );
  return (
    <section aria-label="Search results">
      {(similarOnly || !tickets.length) && (
        <p className="column-note">No tickets match “{query.trim()}”.{similarOnly && " Similar ones:"}</p>
      )}
      <CappedList
        id={`module-search:${module.id}:${query.trim()}`}
        items={tickets}
        row={(ticket) => <TicketColumnRow ticket={ticket} />}
      />
    </section>
  );
}

function Conversations({ module }: { module: PhoneModule }) {
  const { board, locked, showSheet } = usePhoneShell();
  const [folded, setFolded] = useFolded(module.id, "conversations", false);
  const conversations = useMemo(() => listedConversations(board, module.id), [board, module.id]);
  return (
    <ColumnGroup
      name="Conversations"
      count={conversations.length}
      waiting={conversations.filter(({ run, ended }) => !ended && isWaiting(run)).length}
      folded={folded}
      onFold={setFolded}
      end={
        <button
          type="button"
          className="group-action"
          aria-label="New conversation"
          disabled={locked}
          onClick={() => showSheet({ kind: "conversation", moduleId: module.id })}
        >
          + New
        </button>
      }
    >
      {!conversations.length && <p className="column-note">No conversations here yet.</p>}
      <CappedList
        id={`column-conversations:${module.id}`}
        items={conversations}
        first={12}
        row={(one) => <ConversationColumnRow conversation={one} />}
      />
    </ColumnGroup>
  );
}

function Stories({ module }: { module: PhoneModule }) {
  const { board } = usePhoneShell();
  const groups = useMemo(() => stateGroups(board, module.id), [board, module.id]);
  if (!groups.length) return <p className="column-note">No tickets here yet.</p>;
  return groups.map((group) => <State key={group.state.id} group={group} moduleId={module.id} />);
}

function State({ group: { state, tickets }, moduleId }: { group: StateGroup; moduleId: string }) {
  const { board } = usePhoneShell();
  const [folded, setFolded] = useFolded(moduleId, state.id, isFinishedState(state));
  return (
    <ColumnGroup
      name={state.name}
      color={state.color}
      count={tickets.length}
      waiting={folded ? tickets.reduce((sum, ticket) => sum + waitingUnder(board, ticket), 0) : 0}
      folded={folded}
      onFold={setFolded}
      end={<StateGear state={state} moduleId={moduleId} />}
    >
      <CappedList
        id={`column:${moduleId}:${state.id}`}
        items={tickets}
        row={(ticket) => <StoryRow ticket={ticket} />}
      />
    </ColumnGroup>
  );
}
