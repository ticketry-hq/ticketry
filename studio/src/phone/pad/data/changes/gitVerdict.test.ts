import { expect, it } from "vitest";

import type { GitRequest } from "./gitAction";
import { gitVerdict, NOTHING_KNOWN, type GitFacts } from "./gitVerdict";

const story = { moduleId: "m", ticketId: "t" };
const own = { moduleId: "m", ticketId: null };
const facts = (over: Partial<GitFacts>): GitFacts => ({ ...NOTHING_KNOWN, dirty: false, commits: 4, unpushed: 2, ...over });
const merge: GitRequest = { checkout: story, action: "merge", destination: "main", destinationCommit: "aaa", token: "x" };
const abort: GitRequest = { checkout: story, action: "abortMerge", mergeId: "m1" };
const ask = (action: "commit" | "push" | "createPullRequest" | "replacePullRequest" | "prepareMerge" | "createWorktree", checkout: GitRequest["checkout"] = story): GitRequest =>
  ({ action, checkout });
const discard: GitRequest = { checkout: story, action: "discardWorktree", confirmed: { dirty: false, ahead: 0 } };

it.each<[string, GitRequest, Partial<GitFacts>, Partial<GitFacts>, string]>([
  ["a commit left nothing behind", ask("commit"), { dirty: true }, { dirty: false, commits: 5 }, "done"],
  ["a commit, and an agent went on", ask("commit"), { dirty: true }, { dirty: true, commits: 5 }, "done"],
  ["a commit that did not happen", ask("commit"), { dirty: true }, { dirty: true }, "not_done"],
  ["a push", ask("push"), {}, { unpushed: 0 }, "done"],
  ["a push, and an agent went on", ask("push"), {}, { unpushed: 1 }, "done"],
  ["a push that did not happen", ask("push"), {}, {}, "not_done"],
  ["a push nobody can count", ask("push"), {}, { unpushed: null }, "cannot_tell"],
  ["a pull request", ask("createPullRequest"), {}, { pullRequestUrl: "/1" }, "done"],
  ["the old pull request is still there", ask("replacePullRequest"), { pullRequestUrl: "/1" }, { pullRequestUrl: "/1" }, "not_done"],
  ["the module's own pull request", ask("createPullRequest", own), {}, { unpushed: 0 }, "cannot_tell"],
  ["an agent", ask("prepareMerge"), {}, {}, "cannot_tell"],
  ["a worktree", ask("createWorktree"), { worktree: "none" }, { worktree: "worktree" }, "half_done"],
  ["a worktree that is still there", discard, { worktree: "worktree" }, { worktree: "worktree" }, "not_done"],
  ["a merge into the branch it came from", merge, { ahead: 4 }, { base: "main", ahead: 0, destinationCommit: "bbb" }, "done"],
  ["a merge that did not happen", merge, { ahead: 4 }, { base: "main", ahead: 4, destinationCommit: "aaa" }, "not_done"],
  ["a branch that somebody moved", merge, { ahead: 4 }, { base: "main", ahead: 4, destinationCommit: "ccc" }, "cannot_tell"],
  ["a merge with conflicts", merge, { ahead: 4 }, { merge: { id: "m2", outcome: "conflicted" } }, "conflicted"],
  ["an abort", abort, { merge: { id: "m1", outcome: "conflicted" } }, { merge: { id: "m1", outcome: "aborted" } }, "aborted"],
  ["the Mac finished first", abort, {}, { merge: { id: "m1", outcome: "merged" } }, "merged"],
  ["a retired conflict", abort, {}, { merge: null }, "cannot_tell"],
  ["another conflict", abort, {}, { merge: { id: "m2", outcome: "aborted" } }, "cannot_tell"],
  ["an abort that did not happen", abort, {}, { merge: { id: "m1", outcome: "conflicted" } }, "not_done"],
])("%s", (_, request, before, after, verdict) => {
  expect(gitVerdict(request, facts(before), facts(after))).toBe(verdict);
});

it("claims nothing when the Mac could not read the checkout", () => {
  for (const request of [ask("commit"), ask("push"), ask("createPullRequest"), ask("createWorktree"), discard]) {
    expect(gitVerdict(request, facts({}), NOTHING_KNOWN)).toBe("cannot_tell");
  }
});
