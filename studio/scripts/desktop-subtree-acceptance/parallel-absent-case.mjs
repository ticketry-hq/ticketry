import assert from "node:assert/strict";
import {realpathSync} from "node:fs";
import {openExistingStory} from "../desktop-studio-ui.mjs";
import {childWorktreeStatus, mergeFacts, prepareMergeRepository} from "./merge-facts.mjs";
import {openCampaignChild} from "./merge-ui.mjs";
import {assertParallelControlAbsent, pressRunSubtreeSerially} from "./subtree-controls.mjs";

/** An identical two-child subtree in Pocock runs serially without any core parallel/Merge surface. */
export async function runParallelAbsentCase({installation, stubs, campaign}) {
  const {browser} = installation;
  const {root, children} = campaign;
  prepareMergeRepository(installation);
  await openExistingStory(browser, root.id);
  await assertParallelControlAbsent(browser);
  assert.equal(await (await browser.$('[data-testid="module-merge-queue"]')).isExisting(), false, "Pocock exposes the Merge queue");
  await pressRunSubtreeSerially(browser);
  for (const child of children) {
    const start = await stubs.waitForStart({workItemId:child.id}, {timeoutMillis:60_000});
    assert.equal(realpathSync(start.cwd), realpathSync(installation.workspaceDirectory), "Pocock launched a run worktree");
    await openCampaignChild(browser, root, child);
    assert.equal((await childWorktreeStatus(browser, child)).kind, "none", "Pocock created a run worktree");
    assert.equal(await (await browser.$('[data-testid="pipeline-merge-step"]')).isExisting(), false, "Pocock displays a Merge step");
    const block = await browser.$('[data-testid="worktree-block"]');
    assert.equal((await block.getText()).includes("Parallel run worktree"), false);
    stubs.release(start.agent_run_id);
    await stubs.waitForCompletion(start.agent_run_id, {timeoutMillis:60_000});
  }
  const facts = await mergeFacts(browser, children);
  assert.deepEqual(facts.worktrees, [], "Pocock persisted run worktrees");
  assert.deepEqual(facts.pipelines, [], "Pocock persisted Merge pipelines");
  await openExistingStory(browser, root.id);
  await assertParallelControlAbsent(browser);
  await installation.waitForTmuxEmpty();
  console.log("Pocock absence passed: serial campaign has no parallel mode, run worktree, Merge step or queue.");
}
