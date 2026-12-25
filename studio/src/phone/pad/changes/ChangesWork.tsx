import type { ChangesPlace } from "../../navigation/navigationStack";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { AgentMessage } from "../../screens/agent/AgentBody";
import type { CheckoutRef } from "../data/changes/changesData";
import { usePadData } from "../data/padData";
import { usePadShell } from "../shell/padShellContext";
import { useAgentsInCheckout } from "./agentsInCheckout";
import { ChangesHeader } from "./ChangesHeader";
import { ConflictSection } from "./ConflictSection";
import { FileReview } from "./FileReview";
import { GitActions } from "./GitActions";
import { GitWorkStatus } from "./GitWorkStatus";
import "./changes.css";

/** The review of one checkout: its files, one diff, and what Git may do with it. */
export default function ChangesWork({ place }: { place: ChangesPlace }) {
  return place.ticketId === null
    ? <ModuleChanges key={place.moduleId} place={place} />
    : <TicketChanges key={place.ticketId} place={place} ticketId={place.ticketId} />;
}

function ModuleChanges({ place }: { place: ChangesPlace }) {
  const { board } = usePhoneShell();
  const checkout: CheckoutRef = { moduleId: place.moduleId, ticketId: null };
  const changes = usePadData().changes.useChanges(checkout, "");
  const facts = changes.read.status === "ready" ? changes.read.value : null;
  return (
    <>
      <ChangesHeader checkout={checkout} name={`${board.moduleById.get(place.moduleId)?.name}, its own folder`} branch={facts?.branch ?? null} changes={changes} />
      <GitWorkStatus checkout={place.moduleId} />
      <FileReview checkout={checkout} changes={changes} stamp="" file={place.file} />
      {facts && !facts.unavailable && <GitActions checkout={checkout} changes={facts} worktree={null} />}
    </>
  );
}

function TicketChanges({ place, ticketId }: { place: ChangesPlace; ticketId: string }) {
  const { board } = usePhoneShell();
  const { showTab } = usePadShell();
  const data = usePadData().changes;
  const stamp = useAgentsInCheckout(board, ticketId);
  const worktree = data.useWorktree(ticketId, stamp);
  const known = worktree.read.status === "ready" ? worktree.read.value : null;
  // A sub-ticket works in its story's folder: from here on that is the one checkout.
  const checkout: CheckoutRef = { moduleId: place.moduleId, ticketId: known?.ownerId ?? ticketId };
  const changes = data.useChanges(checkout, stamp);
  const ticket = board.ticketById.get(checkout.ticketId!);
  const facts = changes.read.status === "ready" ? changes.read.value : null;

  if (known && known.kind !== "worktree") {
    return (
      <>
        <ChangesHeader checkout={checkout} name={ticket?.name ?? "This ticket"} branch={null} changes={worktree} />
        <GitWorkStatus checkout={checkout.ticketId!} />
        <AgentMessage text="This ticket has no worktree now." />
        <div className="dock">
          <button
            type="button"
            className="tool"
            onClick={() => showTab({ screen: "changes", moduleId: place.moduleId, ticketId: null })}
          >
            See the module's own folder
          </button>
        </div>
      </>
    );
  }
  return (
    <>
      <ChangesHeader checkout={checkout} name={ticket?.name ?? "A ticket that is not on the board"} branch={known?.branch ?? null} changes={changes} />
      <GitWorkStatus checkout={checkout.ticketId!} />
      <ConflictSection moduleId={place.moduleId} ticketId={checkout.ticketId!} stamp={stamp} />
      <FileReview checkout={checkout} changes={changes} stamp={stamp} file={place.file} />
      {facts && known && <GitActions checkout={checkout} changes={facts} worktree={known} />}
    </>
  );
}
