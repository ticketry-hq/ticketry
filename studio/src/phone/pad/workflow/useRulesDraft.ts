import { useCallback, useMemo } from "react";

import { usePhoneShell } from "../../parts/phoneShellContext";
import type { RulesChange } from "../data/workflow/workflowData";
import { useTextDraft } from "../editor/useTextDraft";

export interface RulesDraft {
  readonly change: RulesChange;
  /** The rules the person was looking at. */
  readonly revision: number;
}

function readChange(text: string): RulesChange | null {
  try {
    const change: unknown = JSON.parse(text);
    return change && typeof change === "object" ? change as RulesChange : null;
  } catch {
    return null;
  }
}

const asText = (change: RulesChange) => JSON.stringify(change);

/**
 * What was changed in one state's rules and not saved yet. It is kept as any
 * unsaved text is, so closing the sheet, turning the iPad or a restart loses
 * nothing.
 */
export function useRulesDraft(typeId: string, stateId: string) {
  const key = `rules:${typeId}:${stateId}`;
  const { unsent } = usePhoneShell();
  const [kept, keep, settle] = useTextDraft(key);
  const draft = useMemo((): RulesDraft | null => {
    const change = kept && readChange(kept.text);
    return change ? { change, revision: Number(kept.version) } : null;
  }, [kept]);
  const setDraft = useCallback(
    (next: RulesDraft | null) =>
      keep(next && {
        text: asText(next.change),
        startedFrom: "",
        version: String(next.revision),
      }),
    [keep],
  );
  /** The Mac has this change now. One made since goes on from the rules as they are saved. */
  const settleChange = useCallback(
    (sent: RulesChange, revision: number) => settle({ sent: asText(sent), version: String(revision) }),
    [settle],
  );
  /** It was refused, and the newest rules were shown with it. Only that change may be saved over them. */
  const renew = useCallback(
    (sent: RulesChange, revision: number) => {
      if (unsent.read().edits[key]?.text === asText(sent)) setDraft({ change: sent, revision });
    },
    [unsent, key, setDraft],
  );
  return { draft, setDraft, settle: settleChange, renew };
}
