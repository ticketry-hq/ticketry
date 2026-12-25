import type { DemoMac } from "../../../demo/demoMac";
import { checkoutKey, type CheckoutChanges, type CheckoutRef } from "../../data/changes/changesData";
import { isSameLoss, LOSS_CHANGED, type GitAnswer, type GitRequest, type GitVerdict } from "../../data/changes/gitAction";
import {
  cleanCheckout,
  conflictedCheckout,
  DEMO_STORY,
  demoCheckout,
  moduleCheckout,
  NO_WORKTREE,
  type ChangesSituation,
  type DemoCheckout,
} from "./demoCheckouts";

const refused = (message: string, code: string | null = null): GitAnswer =>
  ({ kind: "refused", message, code });

const without = (changes: CheckoutChanges, ...done: string[]): CheckoutChanges => ({
  ...changes, offers: changes.offers.filter((offer) => !done.includes(offer)),
});

/** What is read of a checkout, each on its own. */
export type DemoReading = "checkouts" | "changes" | "worktree" | "diff" | "preview" | "conflict";

/** The demo Mac's Git: it does what it is asked to its own invented checkouts. */
export class DemoGit {
  /** Every request with the operation id it came under. */
  readonly asked: { readonly request: GitRequest; readonly operationId: string }[] = [];
  /** Readings that fail for as long as they are named here. */
  readonly unreadable = new Set<DemoReading>();
  private readonly checkouts = new Map<string, DemoCheckout>();
  private readonly finished = new Set<string>();
  private previews = 1;

  constructor(private readonly mac: DemoMac) {}

  get situation(): ChangesSituation {
    return (this.mac.situation.changes as ChangesSituation | undefined) ?? "uncommitted";
  }

  read({ ticketId, moduleId }: CheckoutRef): DemoCheckout {
    const kept = this.checkouts.get(ticketId ?? moduleId);
    if (kept) return kept;
    if (ticketId === null) return { ...cleanCheckout, changes: moduleCheckout };
    const board = this.mac.read().tickets;
    const parent = board.find(({ id }) => id === ticketId)?.parentId;
    return (parent ?? ticketId) === DEMO_STORY
      ? this.checkouts.get(DEMO_STORY) ?? demoCheckout(this.situation)
      : { ...demoCheckout("no-worktree"), worktree: { ...NO_WORKTREE, ownerId: parent ?? ticketId } };
  }

  /** Somebody edits, commits or tidies up on the Mac, which tells this app nothing. */
  changeOnMac(checkout: CheckoutRef, change: (now: DemoCheckout) => Partial<DemoCheckout>): void {
    this.checkouts.set(checkoutKey(checkout), { ...this.read(checkout), ...change(this.read(checkout)) });
  }

  /** Somebody commits to the branch a merge would go to. */
  moveDestination(checkout: CheckoutRef): void {
    const { preview } = this.read(checkout);
    this.previews += 1;
    this.write(checkout, {
      preview: { ...preview, destinationCommit: `${this.previews}b7c6d5e4f30a1b2c3d4e5f60718293a4b5c6d7`, token: `preview-${this.previews}` },
    });
  }

  async perform(request: GitRequest, operationId: string): Promise<GitAnswer> {
    this.asked.push({ request, operationId });
    await wait(this.mac.pace.answer * 3);
    if (this.mac.read().connection.state !== "live") return { kind: "silence" };
    const first = this.asked.filter((one) => one.operationId === operationId).length === 1;
    switch (this.situation) {
      case "never-answers": return new Promise(() => {});
      case "silent-not-done": if (first) return { kind: "silence" }; break;
      case "silent-done":
        this.act(request, operationId);
        return { kind: "silence" };
      case "untrusted-worktree": {
        const done = this.act(request, operationId);
        return first && request.action === "createWorktree"
          ? { kind: "untrusted", message: "Codex is set not to trust it. Change that in Codex on your Mac." }
          : done;
      }
      case "push-refused":
        if (request.action === "push") {
          return refused("The remote branch has commits this one does not. Pull them first.", "worktree_push_non_fast_forward");
        }
        break;
      case "moved-meanwhile":
        if (this.previews === 1) this.moveDestination(request.checkout);
    }
    return this.act(request, operationId);
  }

  async check(request: GitRequest): Promise<GitVerdict> {
    while (this.mac.read().connection.state !== "live") await wait(50);
    await wait(this.mac.pace.answer * 3);
    const { action, checkout } = request;
    if (action === "prepareMerge" || (action === "createPullRequest" && !checkout.ticketId)) return "cannot_tell";
    return this.situation === "silent-done" ? "done" : "not_done";
  }

  /** The Mac does each operation id once, however often it arrives. */
  private act(request: GitRequest, operationId: string): GitAnswer {
    const { checkout } = request;
    const { changes, worktree, preview, conflict } = this.read(checkout);
    if (this.finished.has(operationId)) return { kind: "done" };
    if (request.action === "merge" && ![preview.token, `preview-${request.destination}`].includes(request.token)) {
      return refused("The merge preview changed. Refresh and confirm it again.", "worktree_merge_preview_stale");
    }
    if (request.action === "discardWorktree" && worktree.kind === "worktree"
      && !isSameLoss(request.confirmed, worktree)) return LOSS_CHANGED;
    this.finished.add(operationId);
    switch (request.action) {
      case "commit":
        this.write(checkout, {
          changes: {
            ...without(changes, "commit"), dirty: false, commits: changes.commits + 1, unpushed: changes.unpushed + 1,
            offers: [...new Set(["push" as const, ...without(changes, "commit").offers])],
          },
          worktree: { ...worktree, dirty: false }, preview: cleanCheckout.preview,
        });
        break;
      case "push":
        this.write(checkout, { changes: { ...without(changes, "push"), unpushed: 0 } });
        break;
      case "createPullRequest":
      case "replacePullRequest":
      case "followUpPullRequest": {
        const url = "https://example.com/pull/14";
        this.write(checkout, {
          changes: {
            ...without(changes, request.action, "push"), unpushed: 0,
            pullRequest: { url, state: "Required checks pending", detail: null },
          },
        });
        return { kind: "done", url };
      }
      case "merge":
        if (this.situation === "merge-conflicts") {
          this.write(checkout, conflictedCheckout);
          return { kind: "done", conflicted: true };
        }
        this.write(checkout, { worktree: { ...worktree, ahead: 0 } });
        break;
      case "finishMerge":
      case "abortMerge":
        if (conflict) this.write(checkout, { conflict: null, preview: cleanCheckout.preview });
        break;
      case "prepareMerge": this.write(checkout, { changes: without(changes, "prepareMerge") }); break;
      case "createWorktree":
        this.write(checkout, {
          ...demoCheckout("nothing-changed"),
          worktree: { ...demoCheckout("nothing-changed").worktree, ownerId: checkout.ticketId! },
        });
        break;
      case "discardWorktree":
      case "cleanUpWorktree": this.write(checkout, demoCheckout("no-worktree")); break;
    }
    return { kind: "done" };
  }

  private write(checkout: CheckoutRef, next: Partial<DemoCheckout>): void {
    this.checkouts.set(checkoutKey(checkout), { ...this.read(checkout), ...next });
    // The Mac has something new to show, though its board is the same.
    this.mac.change({});
  }
}

const wait = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));
