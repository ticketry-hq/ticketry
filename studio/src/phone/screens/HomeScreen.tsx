import { useMemo } from "react";

import { useRemembered } from "../navigation/screenMemory";
import { placeKey } from "../navigation/navigationStack";
import {
  isEarlier,
  isFinishedState,
  moduleCounts,
  nowItems,
  stateGroups,
  type ModuleCounts,
  type NowItem,
  type StateGroup,
} from "../parts/boardSelectors";
import { CappedList } from "../parts/CappedList";
import { ConversationRow } from "../parts/ConversationRow";
import { FoldIcon } from "../parts/icons";
import { usePhoneShell } from "../parts/phoneShellContext";
import { readableColor } from "../parts/readableColor";
import { subjectKey } from "../parts/runSubject";
import { Screen } from "../parts/Screen";
import { TicketRow } from "../parts/TicketRow";
import { ToastPlace } from "../parts/toast";
import { ConversationsSection } from "./ConversationsSection";
import { ModuleTabs } from "./ModuleTabs";

/** What is running or waiting, then conversations, then the modules (All) or one module's tickets by state. */
export function HomeScreen({ moduleId }: { moduleId: string | null }) {
  const { board } = usePhoneShell();
  // A tab of this iPad may be one the Mac hides.
  const counts = useMemo(() => moduleCounts(board, board.allModules), [board]);
  // One removed on the Mac falls back to All. On a phone, so does a hidden one: the shell sees to that.
  const current = moduleId && board.moduleById.has(moduleId) ? moduleId : null;
  return (
    <>
      <ModuleTabs current={current} counts={counts} />
      <Screen place={placeKey({ screen: "home", moduleId: current })} className="home">
        <NowSection moduleId={current} />
        <ConversationsSection moduleId={current} />
        {current ? <ModuleTickets moduleId={current} /> : <ModuleList counts={counts} />}
      </Screen>
      <ToastPlace at="home" />
    </>
  );
}

function NowSection({ moduleId }: { moduleId: string | null }) {
  const { board } = usePhoneShell();
  const { items, earlier } = useMemo(() => {
    const all = nowItems(board, moduleId);
    return {
      items: all.filter(({ run }) => !isEarlier(run)),
      earlier: all.filter(({ run }) => isEarlier(run)),
    };
  }, [board, moduleId]);
  return (
    <section aria-label="Now">
      <div className="h">
        <span>Now</span>
        <span className="mut">{items.length || "Nothing running"}</span>
      </div>
      <NowRows items={items} showModule={moduleId === null} />
      {earlier.length > 0 && <EarlierItems items={earlier} showModule={moduleId === null} />}
    </section>
  );
}

function NowRows({ items, showModule }: { items: readonly NowItem[]; showModule: boolean }) {
  return items.map(({ subject }) =>
    subject.kind === "ticket" ? (
      <TicketRow key={subjectKey(subject)} ticket={subject.ticket} inNow showModule={showModule} />
    ) : (
      <ConversationRow
        key={subjectKey(subject)}
        conversation={subject.conversation}
        inNow
        showModule={showModule}
      />
    ));
}

/** Failures and results nobody looked at for a day, folded so they do not bury today's. */
function EarlierItems({ items, showModule }: { items: readonly NowItem[]; showModule: boolean }) {
  const [open, setOpen] = useRemembered("open:earlier", false);
  return (
    <>
      <button type="button" className="h fold" aria-expanded={open} onClick={() => setOpen(!open)}>
        <span>Earlier</span>
        <span className="mut">
          {items.length}
          <FoldIcon />
        </span>
      </button>
      {open && <NowRows items={items} showModule={showModule} />}
    </>
  );
}

function ModuleList({ counts }: { counts: ReadonlyMap<string, ModuleCounts> }) {
  const { board, selectModule } = usePhoneShell();
  return (
    <section aria-label="Modules">
      <div className="h">
        <span>Modules</span>
        <span className="mut">{board.modules.length}</span>
      </div>
      {!board.modules.length && <p className="p">Add a module in Ticketry on your Mac.</p>}
      {board.modules.map((module) => {
        const count = counts.get(module.id);
        return (
          <div className="item" key={module.id}>
            <button type="button" className="main" onClick={() => selectModule(module.id)}>
              <b>{module.name}</b>
              <small>
                {count?.open ?? 0} open{count?.active ? ` · ${count.active} active` : ""}
              </small>
            </button>
            <span className="mut chevron">
              <FoldIcon />
            </span>
          </div>
        );
      })}
    </section>
  );
}

function ModuleTickets({ moduleId }: { moduleId: string }) {
  const { board } = usePhoneShell();
  const groups = useMemo(() => stateGroups(board, moduleId), [board, moduleId]);
  const module = board.moduleById.get(moduleId);
  return (
    <>
      {module && !module.folderLinked && (
        <p className="warn">No folder linked. Link one on your Mac to start work here.</p>
      )}
      {!groups.length && <p className="p">No tickets here yet.</p>}
      {groups.map((group) => (
        <StateSection key={group.state.id} group={group} moduleId={moduleId} />
      ))}
    </>
  );
}

function StateSection({ group, moduleId }: { group: StateGroup; moduleId: string }) {
  const { state, tickets } = group;
  // One choice per state for every module, as the person thinks of "Done".
  const [open, setOpen] = useRemembered(`open:${state.id}`, !isFinishedState(state));
  return (
    <section aria-label={state.name}>
      <button type="button" className="h fold" aria-expanded={open} onClick={() => setOpen(!open)}>
        <span style={{ color: readableColor(state.color) }}>{state.name}</span>
        <span className="mut">
          {tickets.length}
          <FoldIcon />
        </span>
      </button>
      {open && (
        <CappedList
          id={`${moduleId}:${state.id}`}
          items={tickets}
          row={(ticket) => <TicketRow ticket={ticket} />}
        />
      )}
    </section>
  );
}
