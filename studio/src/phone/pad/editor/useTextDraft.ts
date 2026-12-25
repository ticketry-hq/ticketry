import { useCallback, useSyncExternalStore } from "react";

import { usePhoneShell } from "../../parts/phoneShellContext";
import type { TextDraft } from "../../parts/unsentText";

/** What the Mac holds now that it has taken a text, or why it did not. */
export interface Taken {
  /** The words that were sent, as they stood in the draft. */
  readonly sent: string;
  readonly version?: string | null;
}

/** One text being edited, kept until it is saved or thrown away. */
export function useTextDraft(key: string) {
  const { unsent } = usePhoneShell();
  const draft = useSyncExternalStore(unsent.subscribe, () => unsent.read().edits[key] ?? null);
  const setDraft = useCallback(
    (next: TextDraft | null) =>
      unsent.update(({ edits: { [key]: _, ...others } }) => ({
        edits: next ? { ...others, [key]: next } : others,
      })),
    [unsent, key],
  );
  /**
   * The Mac has these words now. A save can be answered long after its box was
   * closed and opened again, so words typed since then stay, as a change to what
   * the Mac has now. True when there are none.
   */
  const settle = useCallback(
    ({ sent, version = null }: Taken): boolean => {
      const now = unsent.read().edits[key];
      const isNewer = !!now && now.text !== sent;
      if (now) setDraft(isNewer ? { text: now.text, startedFrom: sent, version } : null);
      return !isNewer;
    },
    [unsent, key, setDraft],
  );
  return [draft, setDraft, settle] as const;
}

/** Whether there are words in it the Mac does not have. */
export const hasChanges = (draft: TextDraft | null) => !!draft && draft.text !== draft.startedFrom;
