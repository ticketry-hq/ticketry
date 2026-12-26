import type { ReactNode } from "react";

/** A file in a ticket's details. One the app cannot open is a line of text, not a dead button. */
export function FileRow({ name, details, onOpen }: { name: string; details: string; onOpen: (() => void) | null }) {
  const words: ReactNode = (
    <span className="grow">
      <b>{name}</b>
      <small>{details}</small>
    </span>
  );
  return onOpen
    ? <button type="button" className="column-row" onClick={onOpen}>{words}</button>
    : <div className="column-row">{words}</div>;
}
