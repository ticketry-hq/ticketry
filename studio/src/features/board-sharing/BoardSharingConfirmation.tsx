import { useEffect, useId, useRef, useState } from "react";
import type { BoardPersonChoice } from "../../runtime/boardSharing";
import { RemoteLaunchConsentSwitch } from "./RemoteLaunchConsentSwitch";
import { settingsButtonClass } from "../../shared/ui/SettingsPrimitives";

export type BoardSharingAction =
  | { kind: "activate" }
  | { kind: "join"; id: string; name: string; sourceMacId?: string; people: ReadonlyArray<{ id: string; name: string }> }
  | { kind: "leave" }
  | { kind: "remove"; id: string; name: string };

export function BoardSharingConfirmation({
  action, busy, cancel, confirm, acceptsRemoteLaunches,
}: {
  action: BoardSharingAction;
  busy: boolean;
  cancel(): void;
  confirm(person: BoardPersonChoice, acceptsRemoteLaunches?: boolean): void;
  acceptsRemoteLaunches?: boolean;
}) {
  const heading = useId();
  const focusTarget = useRef<HTMLHeadingElement>(null);
  useEffect(() => { focusTarget.current?.focus(); }, []);
  const [personId, setPersonId] = useState("");
  const [name, setName] = useState("");
  const [consentChoice, setConsentChoice] = useState<boolean>();
  const acceptsLaunches = consentChoice ?? acceptsRemoteLaunches;
  const needsPerson = action.kind === "activate" || action.kind === "join";
  const title = {
    activate: "Turn sharing on",
    join: "Join board",
    leave: "Turn sharing off",
    remove: "Remove Mac",
  }[action.kind];

  return (
    <form
      aria-labelledby={heading}
      className="space-y-3 border border-pane-border p-3"
      onSubmit={(event) => {
        event.preventDefault();
        confirm(
          personId ? { kind: "existing", id: personId } : { kind: "new", name: name.trim() },
          acceptsLaunches,
        );
      }}
    >
      <h3 id={heading} ref={focusTarget} tabIndex={-1} className="font-medium">{title}</h3>
      {action.kind === "join" && (
        <p>This Mac’s board will be replaced by the board on {action.name}. A backup of this Mac’s board will be saved first.</p>
      )}
      {action.kind === "leave" && <p>This Mac keeps its copy of the board. Sharing stops on this Mac. A connected Mac can receive unused ticket numbers.</p>}
      {action.kind === "remove" && <p>{action.name} will be removed from this board and will no longer sync.</p>}
      {needsPerson && (
        <fieldset disabled={busy} className="space-y-2">
          <legend>Whose Mac is this?</legend>
          {action.kind === "join" && action.people.length > 0 && (
            <label className="grid gap-1">
              Person on this board
              <select value={personId} onChange={(event) => setPersonId(event.target.value)}>
                <option value="">New person</option>
                {action.people.map((person) => <option key={person.id} value={person.id}>{person.name}</option>)}
              </select>
            </label>
          )}
          {!personId && (
            <label className="grid gap-1">
              Name
              <input
                required
                value={name}
                onChange={(event) => setName(event.target.value)}
                className="border border-pane-border bg-pane-bg px-2 py-1"
              />
            </label>
          )}
        </fieldset>
      )}
      {needsPerson && (
        <>
          <p>Sharing turns on <strong>Keep Ticketry running in the background</strong>. You can change it in Startup.</p>
          <RemoteLaunchConsentSwitch checked={acceptsLaunches ?? false} disabled={busy || acceptsLaunches === undefined} onChange={setConsentChoice} />
        </>
      )}
      <div className="flex flex-wrap gap-2">
        <button type="button" disabled={busy} onClick={cancel} className={settingsButtonClass("secondary")}>Cancel</button>
        <button type="submit" disabled={busy || (needsPerson && !personId && !name.trim())} className={settingsButtonClass("primary")}>
          {busy ? "Working…" : title}
        </button>
      </div>
    </form>
  );
}
