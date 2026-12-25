import { Fragment, useEffect, useLayoutEffect, useRef, useState, type RefObject } from "react";

import { Markdown } from "../../parts/markdown";
import { usePhoneShell } from "../../parts/phoneShellContext";
import type { TextDraft } from "../../parts/unsentText";
import { TextComparison } from "./TextComparison";
import { hasChanges, useTextDraft } from "./useTextDraft";
import "./text-editor.css";

/** What the Mac has now, when it is not what the edit started from. */
export interface MacText {
  readonly text: string;
  readonly version: string | null;
}

export type SaveTextResult =
  /** `version` is the Mac's mark of what it has now, where it keeps one. */
  | { readonly ok: true; readonly version?: string | null }
  | { readonly ok: false; readonly message: string }
  /** Not saved: the Mac's text is another one by now. */
  | { readonly ok: false; readonly changed: MacText };

/**
 * A plain box for Markdown with a formatted preview, for descriptions and
 * documents alike. Nothing reaches the Mac before Save, and Save never
 * replaces a text that changed meanwhile without asking.
 */
export function TextEditor({
  draftKey,
  label,
  mac,
  save,
  onDone,
}: {
  /** What the draft is kept under; see {@link useTextDraft}. */
  draftKey: string;
  /** What is edited: “Description”, or a file's name. */
  label: string;
  /** The text as the Mac has it now. */
  mac: MacText;
  /** Stores `draft.text` if the Mac still has what the draft started from. */
  save: (draft: TextDraft) => Promise<SaveTextResult>;
  /** The editor closes: saved, thrown away, or left with its draft kept. */
  onDone: (saved: boolean) => void;
}) {
  const { locked, say, sayProblem } = usePhoneShell();
  const [kept, setDraft, settle] = useTextDraft(draftKey);
  const draft = kept ?? { text: mac.text, startedFrom: mac.text, version: mac.version };
  const [preview, setPreview] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [conflict, setConflict] = useState<MacText | null>(null);
  const [discarding, setDiscarding] = useState(false);
  const box = useRef<HTMLTextAreaElement>(null);
  const section = useRef<HTMLElement>(null);
  const discardButton = useRef<HTMLButtonElement>(null);
  const mounted = useMounted();
  const changed = hasChanges(draft);
  const macMoved = mac.text !== draft.startedFrom;

  useLayoutEffect(() => {
    if (!preview && !conflict) box.current?.focus({ preventScroll: true });
  }, [preview, conflict]);

  useWholeInView(section);

  const store = async (next: TextDraft) => {
    setBusy(true);
    setProblem(null);
    const result = await save(next);
    if (result.ok) {
      const isAll = settle({ sent: next.text, version: result.version });
      say("Saved");
      // Also when this editor is gone: one opened again on the same words is done too.
      if (isAll) onDone(true);
      else if (mounted.current) setBusy(false);
      return;
    }
    if (!mounted.current) {
      sayProblem(`${label} was not saved. Your words are kept.`);
      return;
    }
    setBusy(false);
    if ("changed" in result) setConflict(result.changed);
    else setProblem(result.message);
  };

  const discard = () => {
    setDraft(null);
    onDone(false);
  };

  const keepEditing = () => {
    setDiscarding(false);
    requestAnimationFrame(() => discardButton.current?.focus());
  };

  if (conflict) {
    return (
      <TextComparison
        label={label}
        mine={draft.text}
        macs={conflict.text}
        busy={busy}
        locked={locked}
        problem={problem}
        onKeepMine={() => {
          const next = { text: draft.text, startedFrom: conflict.text, version: conflict.version };
          setDraft(next);
          void store(next);
        }}
        onTakeMacs={discard}
        onBack={() => setConflict(null)}
      />
    );
  }

  return (
    <section
      ref={section}
      className="text-editor"
      aria-label={`Edit ${label}`}
      onKeyDown={(event) => {
        if (event.key !== "Enter" || !(event.metaKey || event.ctrlKey)) return;
        event.preventDefault();
        if (changed && !busy && !locked) void store(draft);
      }}
    >
      <div className="editor-bar">
        <div className="editor-modes" role="group" aria-label="View">
          <button type="button" aria-pressed={!preview} onClick={() => setPreview(false)}>Write</button>
          <button type="button" aria-pressed={preview} onClick={() => setPreview(true)}>Preview</button>
        </div>
        {macMoved && (
          <button type="button" className="inline" onClick={() => setConflict(mac)}>
            It changed on your Mac. Compare
          </button>
        )}
      </div>
      {preview ? (
        <div className="editor-preview" tabIndex={0} role="region" aria-label="Preview">
          {draft.text.trim() ? <Markdown text={draft.text} /> : <p className="p mut">Nothing written yet.</p>}
        </div>
      ) : (
        <textarea
          ref={box}
          aria-label={label}
          spellCheck
          readOnly={busy}
          value={draft.text}
          onChange={(event) => setDraft({ ...draft, text: event.target.value })}
        />
      )}
      {problem && <p className="problem" role="alert">{problem}</p>}
      {locked && <p className="warn">Your Mac is offline. Your words are kept here until it is back.</p>}
      <div className="editor-actions">
        {discarding ? (
          // Keyed, so that its buttons are new ones and the first can take the focus.
          <Fragment key="ask">
            <span className="grow">Throw away what you changed?</span>
            <button type="button" className="tool" autoFocus onClick={keepEditing}>Keep it</button>
            <button type="button" className="tool danger" onClick={discard}>Throw away</button>
          </Fragment>
        ) : (
          <Fragment key="usual">
            <button
              type="button"
              className="tool primary"
              disabled={!changed || busy || locked}
              onClick={() => void store(draft)}
            >
              {busy ? "Saving…" : problem ? "Try again" : "Save"}
            </button>
            <button
              type="button"
              className="tool"
              onClick={() => {
                if (!changed) setDraft(null);
                else say("Draft kept");
                onDone(false);
              }}
            >
              Close
            </button>
            {changed && (
              <button
                ref={discardButton}
                type="button"
                className="tool danger"
                disabled={busy}
                onClick={() => setDiscarding(true)}
              >
                Discard…
              </button>
            )}
          </Fragment>
        )}
      </div>
    </section>
  );
}

/** Opened half off the screen, or half covered by the keyboard, it comes into view as a whole. */
function useWholeInView(section: RefObject<HTMLElement>) {
  useLayoutEffect(() => {
    const reveal = () => {
      section.current?.scrollIntoView?.({ block: "nearest" });
    };
    // The app takes its new height in the same event, so look after that.
    const afterLayout = () => requestAnimationFrame(reveal);
    reveal();
    window.visualViewport?.addEventListener("resize", afterLayout);
    return () => window.visualViewport?.removeEventListener("resize", afterLayout);
  }, [section]);
}

function useMounted() {
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  return mounted;
}
