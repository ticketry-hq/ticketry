import { useMemo } from "react";

import { useKeptChoice } from "../navigation/keptChoice";
import { listedConversations } from "../parts/boardSelectors";
import { CappedList } from "../parts/CappedList";
import { ConversationRow } from "../parts/ConversationRow";
import { FoldIcon, PlusIcon } from "../parts/icons";
import { usePhoneShell } from "../parts/phoneShellContext";

/** On All they stand above the modules, so only the newest few show at first. */
const FIRST_ON_ALL = 5;

/** One module's conversations, or (null) every module's. Folded once is folded everywhere. */
export function ConversationsSection({ moduleId }: { moduleId: string | null }) {
  const { board, locked, showSheet } = usePhoneShell();
  const [folded, setFolded] = useKeptChoice("conversations-folded", false);
  const conversations = useMemo(() => listedConversations(board, moduleId), [board, moduleId]);
  const live = conversations.filter(({ ended }) => !ended).length;
  // The + button offers a new one everywhere; an empty list on All would only push the modules down.
  if (!moduleId && !conversations.length) return null;
  return (
    <section aria-label="Conversations">
      <button
        type="button"
        className="h fold"
        aria-expanded={!folded}
        onClick={() => setFolded(!folded)}
      >
        <span>Conversations</span>
        <span className="mut">
          {live} live
          <FoldIcon />
        </span>
      </button>
      {!folded && (
        <>
          {!conversations.length && <p className="p mut">No conversations here yet.</p>}
          <CappedList
            id={`conversations:${moduleId ?? "all"}`}
            items={conversations}
            first={moduleId ? undefined : FIRST_ON_ALL}
            row={(one) => <ConversationRow conversation={one} showModule={!moduleId} />}
          />
          {moduleId && (
            <button
              type="button"
              className="add-row"
              disabled={locked}
              onClick={() => showSheet({ kind: "conversation", moduleId })}
            >
              <PlusIcon />
              New conversation
            </button>
          )}
        </>
      )}
    </section>
  );
}
