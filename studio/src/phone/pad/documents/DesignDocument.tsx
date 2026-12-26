import { useLayoutEffect } from "react";

import type { PadDocument } from "../data/documents/documentsData";
import { usePadData } from "../data/padData";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { useDesignShelf } from "./DesignShelf";
import { NotRead } from "./NotRead";

/**
 * An HTML design. Its frame stands on the shelf, not here: a frame that is
 * unmounted starts again from the top.
 */
export function DesignDocument({ document }: { document: PadDocument }) {
  const { locked } = usePhoneShell();
  // A frame cannot say that it failed. Reading the file first can.
  const text = usePadData().documents.useText(document);
  const shelf = useDesignShelf();
  const { id, label, address } = document;
  const version = text.status === "ready" ? text.value.version : null;
  const canShow = text.status === "ready" && (!locked || shelf.holds(id));
  const { show } = shelf;
  useLayoutEffect(
    () => (canShow ? show({ id, label, address, version }) : undefined),
    [canShow, show, id, label, address, version],
  );
  if (canShow) return null;
  return (
    <main className="screen" tabIndex={-1}>
      {text.status === "loading"
        ? <p className="p mut">Loading…</p>
        : <NotRead what="This design" message={text.status === "failed" ? text.message : ""} />}
    </main>
  );
}
