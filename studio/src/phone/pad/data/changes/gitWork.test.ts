import { expect, it, vi } from "vitest";

import type { GitAnswer, GitRequest, GitVerdict } from "./gitAction";
import { createGitWork } from "./gitWork";

const story = { moduleId: "m", ticketId: "t" };
const commit: GitRequest = { checkout: story, action: "commit" };
const silence: GitAnswer = { kind: "silence" };

/** Git work on a Mac that gives these answers, and says this of its state. */
function work(answers: GitAnswer[], verdicts: GitVerdict[] = []) {
  const ids: string[] = [];
  const perform = vi.fn(async (_: GitRequest, operationId: string) => {
    ids.push(operationId);
    return answers.shift() ?? { kind: "done" as const };
  });
  const git = createGitWork({
    perform, remember: async () => null, check: async () => verdicts.shift()!, onChanged: () => {},
  });
  const reach = (step: string, key = "t") => vi.waitFor(() => expect(git.read(key)?.step).toBe(step));
  return { git, ids, reach };
}

it("asks the Mac's state when no answer comes, and repeats under the same id", async () => {
  const { git, ids, reach } = work([silence, silence], ["not_done", "done"]);
  git.start(commit);
  expect(git.read("t")?.step).toBe("running");
  await reach("not_done");
  git.retry("t");
  await reach("done");
  expect(ids).toEqual([ids[0], ids[0]]);
  git.start(commit);
  await vi.waitFor(() => expect(ids).toHaveLength(3));
  expect(ids[2]).not.toBe(ids[0]);
});

it("looks again instead of telling a repeat that failed only because the first try had worked", async () => {
  const { git, reach } = work(
    [silence, { kind: "refused", message: "Nothing to commit.", code: "worktree_commit_no_changes" }],
    ["not_done", "done"],
  );
  git.start(commit);
  await reach("not_done");
  git.retry("t");
  await reach("done");
});

it("tells a first refusal in the Mac's words", async () => {
  const { git, reach } = work([{ kind: "refused", message: "Nothing to commit.", code: "worktree_commit_no_changes" }]);
  git.start(commit);
  await reach("refused");
  expect(git.read("t")).toMatchObject({ message: "Nothing to commit.", outOfDate: false });
  git.dismiss("t");
  expect(git.read("t")).toBeNull();
});

it("offers no second try for the one action that could happen twice", async () => {
  const { git, reach } = work([silence, silence], ["cannot_tell", "cannot_tell"]);
  git.start({ checkout: { moduleId: "m", ticketId: null }, action: "createPullRequest" });
  await reach("cannot_tell", "m");
  expect(git.read("m")).toMatchObject({ mayRetry: false });
  git.start({ checkout: story, action: "prepareMerge" });
  await reach("cannot_tell");
  expect(git.read("t")).toMatchObject({ mayRetry: true });
});

it("does one thing at a time in a checkout, and settles a merge under its own id", async () => {
  const { git, ids, reach } = work([]);
  git.start({ checkout: story, action: "finishMerge", mergeId: "merge-1" });
  git.start(commit);
  git.dismiss("t");
  await reach("done");
  expect(ids).toEqual(["merge-1"]);
});

it("finishes a worktree that is made but may not be trusted, once and under the same id", async () => {
  const create: GitRequest = { checkout: story, action: "createWorktree" };
  const { git, ids, reach } = work([silence], ["half_done"]);
  git.start(create);
  await reach("done");
  expect(ids).toEqual([ids[0], ids[0]]);

  const quiet = work([silence, silence], ["half_done", "half_done"]);
  quiet.git.start(create);
  await quiet.reach("cannot_tell");
  expect(quiet.git.read("t")).toMatchObject({ mayRetry: true });
  expect(quiet.ids).toHaveLength(2);
});
