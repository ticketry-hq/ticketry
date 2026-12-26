import { useMemo } from "react";

import { useRemembered } from "../../navigation/screenMemory";
import { isEarlier, isWaiting, nowItems, type NowItem } from "../../parts/boardSelectors";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { subjectKey } from "../../parts/runSubject";
import { ColumnGroup } from "./ColumnGroup";
import { ConversationColumnRow, TicketColumnRow } from "./ColumnRow";
import { ColumnScroll } from "./ColumnScroll";

/** Every module's agents in the phone's order: the longest wait first, then what needs a look. */
export function NowColumn() {
  const { board } = usePhoneShell();
  const { waiting, others, earlier } = useMemo(() => {
    const items = nowItems(board, null);
    return {
      waiting: items.filter(({ run }) => isWaiting(run)),
      others: items.filter(({ run }) => !isWaiting(run) && !isEarlier(run)),
      earlier: items.filter(({ run }) => isEarlier(run)),
    };
  }, [board]);
  return (
    <>
      <h2 className="column-title">
        Now <small className="mut">every module</small>
      </h2>
      <ColumnScroll id="now">
        <NowGroup name="Needs you" items={waiting} none="Nothing is waiting." />
        <NowGroup name="Also running or finished" items={others} none="Nothing is running." />
        {earlier.length > 0 && <NowGroup name="Earlier" items={earlier} startFolded />}
      </ColumnScroll>
    </>
  );
}

function NowGroup({
  name,
  items,
  none,
  startFolded = false,
}: {
  name: string;
  items: readonly NowItem[];
  none?: string;
  startFolded?: boolean;
}) {
  const [folded, setFolded] = useRemembered(`now-folded:${name}`, startFolded);
  return (
    <ColumnGroup
      name={name}
      count={items.length}
      waiting={items.filter(({ run }) => isWaiting(run)).length}
      folded={folded}
      onFold={setFolded}
    >
      {!items.length && <p className="column-note">{none}</p>}
      {items.map(({ subject }) =>
        subject.kind === "ticket" ? (
          <TicketColumnRow key={subjectKey(subject)} ticket={subject.ticket} showModule />
        ) : (
          <ConversationColumnRow
            key={subjectKey(subject)}
            conversation={subject.conversation}
            showModule
          />
        ))}
    </ColumnGroup>
  );
}
