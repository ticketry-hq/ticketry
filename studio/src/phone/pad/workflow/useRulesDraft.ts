import { useCallback, useMemo } from "react";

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

/**
 * What was changed in one state's rules and not saved yet. It is kept as any
 * unsaved text is, so closing the sheet, turning the iPad or a restart loses
 * nothing.
 */
export function useRulesDraft(typeId: string, stateId: string) {
  const [kept, keep] = useTextDraft(`rules:${typeId}:${stateId}`);
  const draft = useMemo((): RulesDraft | null => {
    const change = kept && readChange(kept.text);
    return change ? { change, revision: Number(kept.version) } : null;
  }, [kept]);
  const setDraft = useCallback(
    (next: RulesDraft | null) =>
      keep(next && {
        text: JSON.stringify(next.change),
        startedFrom: "",
        version: String(next.revision),
      }),
    [keep],
  );
  return [draft, setDraft] as const;
}
