import { useRef } from "react";

import { usePhoneShell } from "../../parts/phoneShellContext";
import { Sheet } from "../../sheets/Sheet";
import type { GitRequest } from "../data/changes/gitAction";
import { usePadData } from "../data/padData";
import { gitQuestion, type AskedAbout, type AskedAction } from "./gitQuestions";

/** Says what one Git action will do, and does it only when the person says yes. */
export function AskSheet({ request, about }: { request: GitRequest; about: AskedAbout }) {
  const { git } = usePadData().changes;
  const { locked, closeSheet } = usePhoneShell();
  const cancel = useRef<HTMLButtonElement>(null);
  const { title, lines, yes, isDestructive } = gitQuestion(request.action as AskedAction, about);
  return (
    <Sheet label={title} focusFirst={cancel} className="git-question">
      <h2 className="sheet-title">{title}</h2>
      {lines.map((line) => <p key={line} className="p">{line}</p>)}
      <button
        type="button"
        className={isDestructive ? "btn stop" : "btn"}
        disabled={locked}
        onClick={() => {
          git.start(request);
          closeSheet();
        }}
      >
        {yes}
      </button>
      <button ref={cancel} type="button" className="btn sec" onClick={closeSheet}>
        Cancel
      </button>
    </Sheet>
  );
}
