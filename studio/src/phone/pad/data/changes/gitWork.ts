import { newOperationId } from "../../../../features/agents/worktrees/internal/operationId";
import { checkoutKey } from "./changesData";
import { isSafeToRepeat, OUT_OF_DATE_CODES, type GitAnswer, type GitRequest, type GitVerdict, type RecoveryOutcome } from "./gitAction";

export type WorkStep =
  | { readonly step: "running" }
  /** No answer came, so its state is being read. */
  | { readonly step: "checking" }
  | { readonly step: "not_done" }
  | { readonly step: "cannot_tell"; readonly mayRetry: boolean }
  /** The worktree is made, but an agent may not work in it yet. */
  | { readonly step: "untrusted"; readonly message: string }
  /** `outOfDate`: what the person confirmed is no longer what would happen. */
  | { readonly step: "refused"; readonly message: string; readonly outOfDate: boolean }
  | { readonly step: "done"; readonly conflicted: boolean; readonly url: string | null };

export type WorkState = WorkStep & { readonly request: GitRequest };

/**
 * The Git work asked for from here, one at a time in each checkout. It outlives
 * the screen that asked: the Mac finishes a write whether or not anyone waits.
 */
export interface GitWork {
  start(request: GitRequest): void;
  /** The same work under the same operation id. */
  retry(key: string): void;
  checkAgain(key: string): void;
  /** Forgets how it ended. */
  dismiss(key: string): void;
  read(key: string): WorkState | null;
  subscribe(listener: () => void): () => void;
}

export const isUnderWay = (work: WorkState | null) =>
  work?.step === "running" || work?.step === "checking";

/** Said to a repeat whose first try had worked after all, or is at it still. */
const FIRST_TRY_COUNTS = new Set([
  "worktree_commit_no_changes",
  "worktree_push_no_commits",
  "worktree_pull_request_already_mapped",
  "worktree_pull_request_not_replaceable",
  "worktree_pull_request_follow_up_ineligible",
  "worktree_operation_busy",
  "worktree_merge_operation_in_progress",
]);

interface Attempt<Before> {
  readonly operationId: string;
  readonly before: Promise<Before>;
}

export function createGitWork<Before>(options: {
  perform(request: GitRequest, operationId: string): Promise<GitAnswer>;
  /** What the checkout was like before, to compare with if no answer comes. */
  remember(request: GitRequest): Promise<Before>;
  /** Settles once the Mac could be asked, however long that takes. */
  check(request: GitRequest, before: Before): Promise<GitVerdict>;
  /** The checkout may look different now. */
  onChanged(request: GitRequest): void;
}): GitWork {
  const works = new Map<string, WorkState>();
  const attempts = new Map<string, Attempt<Before>>();
  const listeners = new Set<() => void>();

  const put = (request: GitRequest, step: WorkStep) => {
    works.set(checkoutKey(request.checkout), { ...step, request });
    listeners.forEach((listener) => listener());
  };

  const settle = (request: GitRequest, step: WorkStep) => {
    put(request, step);
    options.onChanged(request);
  };

  // The other device can settle a conflict while the question is open.
  function recovered(request: GitRequest, outcome: RecoveryOutcome) {
    const expected = request.action === "finishMerge" ? "merged" : "aborted";
    if (outcome === expected) return settle(request, { step: "done", conflicted: false, url: null });
    const message = outcome === "merged" ? "The merge already finished." : "The merge was already aborted.";
    settle(request, { step: "refused", message, outOfDate: false });
  }

  async function check(request: GitRequest, attempt: Attempt<Before>, repeated = false): Promise<void> {
    settle(request, { step: "checking" });
    const verdict = await options.check(request, await attempt.before);
    switch (verdict) {
      case "merged":
      case "aborted": return recovered(request, verdict);
      case "done":
      case "conflicted":
        return settle(request, { step: "done", conflicted: verdict === "conflicted", url: null });
      case "not_done": return settle(request, { step: "not_done" });
      case "half_done":
        if (!repeated) return run(request, attempt, true);
        return settle(request, { step: "cannot_tell", mayRetry: true });
      case "cannot_tell":
        return settle(request, { step: "cannot_tell", mayRetry: isSafeToRepeat(request) });
    }
  }

  async function run(request: GitRequest, attempt: Attempt<Before>, repeated: boolean): Promise<void> {
    put(request, { step: "running" });
    const answer = await options.perform(request, attempt.operationId);
    if (answer.kind === "silence") return check(request, attempt, repeated);
    if (answer.kind === "untrusted") return settle(request, { step: "untrusted", message: answer.message });
    if (answer.kind === "recovery") return recovered(request, answer.outcome);
    if (answer.kind === "done") {
      return settle(request, {
        step: "done", conflicted: answer.conflicted ?? false, url: answer.url ?? null,
      });
    }
    const { message, code } = answer;
    if (repeated && code && FIRST_TRY_COUNTS.has(code)) return check(request, attempt, repeated);
    settle(request, { step: "refused", message, outOfDate: code !== null && OUT_OF_DATE_CODES.has(code) });
  }

  const again = (key: string, act: (request: GitRequest, attempt: Attempt<Before>) => Promise<void>) => {
    const work = works.get(key) ?? null;
    const attempt = attempts.get(key);
    if (work && attempt && !isUnderWay(work)) void act(work.request, attempt);
  };

  return {
    start(request) {
      const key = checkoutKey(request.checkout);
      if (isUnderWay(works.get(key) ?? null)) return;
      const attempt = {
        // Finishing and aborting settle the merge itself, so they go by its id.
        operationId: "mergeId" in request ? request.mergeId : newOperationId(),
        before: options.remember(request),
      };
      attempts.set(key, attempt);
      void run(request, attempt, false);
    },
    retry: (key) => again(key, (request, attempt) => run(request, attempt, true)),
    checkAgain: (key) => again(key, (request, attempt) => check(request, attempt)),
    dismiss(key) {
      if (isUnderWay(works.get(key) ?? null) || !works.delete(key)) return;
      listeners.forEach((listener) => listener());
    },
    read: (key) => works.get(key) ?? null,
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  };
}
