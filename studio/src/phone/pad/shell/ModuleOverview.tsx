import { useMemo } from "react";

import { isEarlier, isWaiting, nowItems, type NowItem } from "../../parts/boardSelectors";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { subjectKey } from "../../parts/runSubject";
import { Screen } from "../../parts/Screen";
import { ConversationColumnRow, TicketColumnRow } from "./ColumnRow";
import { usePadShell } from "./padShellContext";

/** Nothing is open: what waits and what runs in this module. */
export function ModuleOverview() {
  const { board } = usePhoneShell();
  const { moduleId } = usePadShell();
  const module = moduleId ? board.moduleById.get(moduleId) : undefined;
  const { waiting, running } = useMemo(() => {
    const items = moduleId ? nowItems(board, moduleId).filter(({ run }) => !isEarlier(run)) : [];
    return {
      waiting: items.filter(({ run }) => isWaiting(run)),
      running: items.filter(({ run }) => !isWaiting(run)),
    };
  }, [board, moduleId]);
  if (!module) return null;
  return (
    <>
      <header className="work-head">
        <div className="grow">
          <small>Nothing open</small>
          <h1>{module.name}</h1>
        </div>
      </header>
      <Screen place={`overview:${module.id}`} className="work">
        <Items name="Needs you" items={waiting} />
        <Items name="Running or finished" items={running} />
        {!waiting.length && !running.length && (
          <p className="p">Pick a Story from the list, or capture an idea.</p>
        )}
      </Screen>
    </>
  );
}

function Items({ name, items }: { name: string; items: readonly NowItem[] }) {
  if (!items.length) return null;
  return (
    <section aria-label={name}>
      <h2 className="h">{name}</h2>
      {items.map(({ subject }) =>
        subject.kind === "ticket" ? (
          <TicketColumnRow key={subjectKey(subject)} ticket={subject.ticket} />
        ) : (
          <ConversationColumnRow key={subjectKey(subject)} conversation={subject.conversation} />
        ))}
    </section>
  );
}
