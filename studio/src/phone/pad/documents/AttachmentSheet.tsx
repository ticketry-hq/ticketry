import { useState } from "react";

import { CloseIcon } from "../../parts/icons";
import { Markdown } from "../../parts/markdown";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { Sheet } from "../../sheets/Sheet";
import type { PadAttachment } from "../data/documents/documentsData";
import { usePadData } from "../data/padData";
import { DesignFrame } from "./DesignFrame";
import { NotRead } from "./NotRead";
import "./documents.css";

/** One attachment, over what the person was reading. */
export function AttachmentSheet({ attachment }: { attachment: PadAttachment }) {
  const { closeSheet } = usePhoneShell();
  return (
    <Sheet label={attachment.name} className="attachment">
      <header>
        <h2 className="sheet-title grow">{attachment.name}</h2>
        <button type="button" className="tool icon" aria-label="Close" onClick={closeSheet}>
          <CloseIcon />
        </button>
      </header>
      {attachment.opens === "image" ? <Picture attachment={attachment} /> : <Words attachment={attachment} />}
    </Sheet>
  );
}

function Picture({ attachment: { name, address } }: { attachment: PadAttachment }) {
  const { locked } = usePhoneShell();
  const [failed, setFailed] = useState(false);
  if (failed) {
    return <NotRead what="This image" message={locked ? "Your Mac is offline." : "Your Mac could not show it."} />;
  }
  return (
    <div className="content picture" tabIndex={0} role="region" aria-label="Content">
      <img src={address} alt={name} onError={() => setFailed(true)} />
    </div>
  );
}

function Words({ attachment }: { attachment: PadAttachment }) {
  const text = usePadData().documents.useText(attachment);
  if (text.status === "loading") return <p className="p mut">Loading…</p>;
  if (text.status === "failed") return <NotRead what="This file" message={text.message} />;
  if (attachment.opens === "html") return <DesignFrame address={attachment.address} label={attachment.name} />;
  return (
    <div className="content" tabIndex={0} role="region" aria-label="Content">
      {attachment.opens === "markdown" ? <Markdown text={text.value.text} /> : <pre>{text.value.text}</pre>}
    </div>
  );
}
