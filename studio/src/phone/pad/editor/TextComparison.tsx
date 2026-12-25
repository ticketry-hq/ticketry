import { useEffect, useRef } from "react";

/** The text changed on the Mac under an edit: both versions, and which one stays is the person's choice. */
export function TextComparison({
  label,
  mine,
  macs,
  busy,
  locked,
  problem,
  onKeepMine,
  onTakeMacs,
  onBack,
}: {
  label: string;
  mine: string;
  macs: string;
  busy: boolean;
  locked: boolean;
  problem: string | null;
  onKeepMine: () => void;
  onTakeMacs: () => void;
  onBack: () => void;
}) {
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => heading.current?.focus(), []);
  return (
    <section className="text-editor" aria-label={`Compare ${label}`}>
      <h2 className="comparison-title" tabIndex={-1} ref={heading}>
        {label} changed on your Mac while you were editing.
      </h2>
      <div className="comparison">
        <Version name="Yours" text={mine} other={macs} />
        <Version name="On your Mac" text={macs} other={mine} />
      </div>
      {problem && <p className="problem" role="alert">{problem}</p>}
      <div className="editor-actions">
        <button type="button" className="tool" disabled={busy || locked} onClick={onKeepMine}>
          {busy ? "Saving…" : "Keep mine"}
        </button>
        <button type="button" className="tool" disabled={busy} onClick={onTakeMacs}>
          Take the Mac’s
        </button>
        <button type="button" className="tool" disabled={busy} onClick={onBack}>
          Back to editing
        </button>
      </div>
    </section>
  );
}

/** Lines the other version does not have are marked; enough to see what is at stake. */
function Version({ name, text, other }: { name: string; text: string; other: string }) {
  const known = new Set(other.split("\n"));
  return (
    <div className="version" role="region" aria-label={name} tabIndex={0}>
      <h3>{name}</h3>
      <pre>
        {text.split("\n").map((line, at) => (
          <span key={at} className={line.trim() && !known.has(line) ? "only-here" : undefined}>
            {line}
            {"\n"}
          </span>
        ))}
      </pre>
    </div>
  );
}
