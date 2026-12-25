import { useCallback, useSyncExternalStore } from "react";

import { usePhoneShell } from "../../parts/phoneShellContext";
import type { TextDraft } from "../../parts/unsentText";

/** One text being edited, kept until it is saved or thrown away. */
export function useTextDraft(key: string): readonly [TextDraft | null, (draft: TextDraft | null) => void] {
  const { unsent } = usePhoneShell();
  const draft = useSyncExternalStore(unsent.subscribe, () => unsent.read().edits[key] ?? null);
  const setDraft = useCallback(
    (next: TextDraft | null) =>
      unsent.update(({ edits: { [key]: _, ...others } }) => ({
        edits: next ? { ...others, [key]: next } : others,
      })),
    [unsent, key],
  );
  return [draft, setDraft];
}

/** Whether there are words in it the Mac does not have. */
export const hasChanges = (draft: TextDraft | null) => !!draft && draft.text !== draft.startedFrom;
