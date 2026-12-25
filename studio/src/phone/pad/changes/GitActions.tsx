import { usePhoneShell } from "../../parts/phoneShellContext";
import { checkoutKey, type CheckoutChanges, type CheckoutRef, type Worktree } from "../data/changes/changesData";
import type { GitActionName } from "../data/changes/gitAction";
import { isUnderWay } from "../data/changes/gitWork";
import { usePadData } from "../data/padData";
import { askAbout } from "./askAbout";
import { MergeAction } from "./MergeAction";
import { useGitWork } from "./useGitWork";

const LABELS: Partial<Record<GitActionName, string>> = {
  commit: "Commit",
  push: "Push…",
  createPullRequest: "Pull request…",
  replacePullRequest: "New pull request…",
  followUpPullRequest: "Follow-up pull request…",
  prepareMerge: "Prepare merge…",
  cleanUpWorktree: "Remove worktree…",
};

/** What the Mac allows with this checkout now, and why not the rest. */
export function GitActions({ checkout, changes, worktree }: {
  checkout: CheckoutRef;
  changes: CheckoutChanges;
  /** Null for the module's own folder, which merges nowhere. */
  worktree: Worktree | null;
}) {
  const { git } = usePadData().changes;
  const { locked, showSheet } = usePhoneShell();
  const busy = isUnderWay(useGitWork(checkoutKey(checkout)));
  const { offers, reasons, pullRequest } = changes;
  const act = (action: GitActionName) => {
    const request = { checkout, action } as Parameters<typeof git.start>[0];
    if (action === "commit") git.start(request);
    else showSheet({ kind: "panel", panel: { part: "changes", name: "ask", request, about: askAbout(changes, worktree) } });
  };
  return (
    <section className="dock git-actions" aria-label="Git actions">
      {pullRequest && (
        <p>
          Pull request: <b>{pullRequest.state}</b>
          {pullRequest.detail && `. ${pullRequest.detail}`}{" "}
          {pullRequest.url && <span className="address">{pullRequest.url}</span>}
        </p>
      )}
      {reasons.map((reason) => <p key={reason}>{reason}</p>)}
      <MergeAction checkout={checkout} worktree={worktree} busy={busy}>
        {offers.map((action, index) => (
          <button
            key={action}
            type="button"
            className={index === 0 ? "tool primary" : "tool"}
            disabled={locked || busy}
            aria-haspopup={action === "commit" ? undefined : "dialog"}
            onClick={() => act(action)}
          >
            {LABELS[action]}
          </button>
        ))}
      </MergeAction>
    </section>
  );
}
