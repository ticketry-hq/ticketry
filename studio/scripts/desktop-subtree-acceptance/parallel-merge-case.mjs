import assert from "node:assert/strict";
import { existsSync, readFileSync, realpathSync } from "node:fs";
import path from "node:path";
import { click, openExistingStory } from "../desktop-studio-ui.mjs";
import { fastForwardCampaignViolations } from "./merge-proof.mjs";
import { childWorktreeStatus, git, prepareMergeRepository, waitForFacts } from "./merge-facts.mjs";
import { expectBothRunOptions, expectQueue, expectRunWorktreeDetails, openRunChanges } from "./merge-ui.mjs";
import {observeCampaign} from "./campaign-observer.mjs";
import {parallelLaunchViolations} from "./parallel-launch.mjs";
import {expectVisibleChildState} from "./subtree-controls.mjs";
import { pressRunSubtree } from "./subtree-controls.mjs";

async function launchIsolatedCampaign({installation, stubs, fixture, campaign}, {held = false} = {}) {
  const {browser, workspaceDirectory} = installation;
  const {root, children} = campaign;
  assert.equal(children.length, 2, "Merge campaigns require two children");
  const initialHead = prepareMergeRepository(installation);
  const changes = children.map((child, index) => ({path: `${root.id}-child-${index + 1}.txt`, contents: `${child.name}\n`}));
  children.forEach((child, index) => stubs.controlWorkItem(child.id, {
    mode: "hold", pipeline: true, change: changes[index],
    merge: held && index === 0 ? "fail" : "rebase", mergeMode: held && index === 0 ? "complete" : "hold",
  }));
  // The root Details press remains the production launch seam.
  await openExistingStory(browser, root.id);
  await pressRunSubtree(browser);
  const starts = [];
  for (const child of children) starts.push(await stubs.waitForStart({workItemId:child.id}, {timeoutMillis:60_000}));
  const observer = observeCampaign({installation, stubs, projectId:fixture.project.id, root, children});
  await observer.waitFor((facts) => parallelLaunchViolations({childIds:children.map((child) => child.id),
    startRecords:facts.startRecords, completionRecords:[], runs:facts.runs, tmuxSessions:facts.tmuxSessions}).length === 0,
    "Both held children to be live simultaneously in separate native sessions");
  await observer.settle(1500, (facts) => facts.startRecords.length !== 2 && "Repeated launch", "Child launched again while held");
  const statuses = [];
  for (const child of children) {
    let status;
    await browser.waitUntil(async () => {
      status = await childWorktreeStatus(browser, child);
      return status.kind === "worktree" && status.ephemeral && status.checkout_present;
    }, {timeout:30_000, timeoutMsg:`${child.name} has no owned run worktree`});
    statuses.push(status);
  }
  assert.notEqual(statuses[0].path, statuses[1].path, "Children share one run worktree");
  for (let index = 0; index < children.length; index += 1) {
    assert.notEqual(statuses[index].path, workspaceDirectory);
    assert.equal(realpathSync(starts[index].cwd), realpathSync(statuses[index].path), "Stub launched outside its child's run worktree");
    await expectRunWorktreeDetails(browser, root, children[index], statuses[index]);
  }
  await openRunChanges(browser, statuses[1].branch);
  await expectBothRunOptions(browser, children);
  return {initialHead, changes, starts, statuses, observer};
}

function integrationFor(facts, child) {
  const pipeline = facts.pipelines.find((row) => row.issueId === child.id);
  return facts.attempts.find((row) => row.pipelineRunId === pipeline?.id && row.mergePhase === "integrated");
}

async function requireIntegrated(browser, children, child) {
  return await waitForFacts(browser, children, (facts) => Boolean(integrationFor(facts, child)), `${child.name} never integrated`);
}

async function requireRemoved(browser, children, statuses) {
  await waitForFacts(browser, children, (facts) => !facts.worktrees.some((row) => children.some((child) => child.id === row.taskId)),
    "Integrated run worktree records were retained");
  for (const status of statuses) assert.equal(existsSync(status.path), false, `Run worktree ${status.path} remains on disk`);
}

/** Two independent checkouts integrate through held real Merge agents in observable FIFO order. */
export async function runParallelMergeCase(context) {
  const {installation, stubs, campaign} = context;
  const {browser, workspaceDirectory} = installation;
  const {root, children} = campaign;
  const {initialHead, changes, starts, statuses, observer} = await launchIsolatedCampaign(context);
  stubs.release(starts[0].agent_run_id);
  await stubs.waitForStep(starts[0].agent_run_id, {phase:"Merge", attempt:1}, {timeoutMillis:60_000});
  stubs.release(starts[1].agent_run_id);
  await waitForFacts(browser, children, (facts) => facts.attempts.some((row) => row.mergePhase === "waiting_for_turn"), "Sibling never entered Merge FIFO queue");
  await expectQueue(browser, root, [`-${children[0].sequence_id}`, "merging", `-${children[1].sequence_id}`, "#1 in merge queue"]);
  // No child's file can reach the module checkout while the Merge holder is held.
  changes.forEach((change) => assert.equal(existsSync(path.join(workspaceDirectory, change.path)), false));
  stubs.releaseMerge(starts[0].agent_run_id, 1);
  let facts = await requireIntegrated(browser, children, children[0]);
  const first = integrationFor(facts, children[0]);
  await stubs.waitForStep(starts[1].agent_run_id, {phase:"Merge", attempt:1}, {timeoutMillis:60_000});
  await expectQueue(browser, root, [`-${children[1].sequence_id}`, "merging"]);
  assert.equal(integrationFor(facts, children[1]), undefined, "Sibling integrated before its Merge agent was released");
  stubs.releaseMerge(starts[1].agent_run_id, 1);
  facts = await requireIntegrated(browser, children, children[1]);
  const second = integrationFor(facts, children[1]);
  const integrations = [first, second].map((attempt, index) => ({
    childId:children[index].id, requestedAt:attempt.requestedAt, integratedRange:attempt.integratedRange,
    parents:git(workspaceDirectory, "show", "-s", "--format=%P", attempt.integratedRange.split("..")[1]).split(" "),
  }));
  assert.deepEqual(fastForwardCampaignViolations({initialHead, finalHead:git(workspaceDirectory,"rev-parse","HEAD"), integrations}), []);
  for (const change of changes) assert.equal(readFileSync(path.join(workspaceDirectory,change.path),"utf8"), change.contents);
  for (const start of starts) await stubs.waitForCompletion(start.agent_run_id, {timeoutMillis:60_000});
  await requireRemoved(browser, children, statuses);
  await expectQueue(browser, root, ["No children waiting to merge."]);
  await installation.waitForTmuxEmpty();
  for (const child of children) await expectVisibleChildState(browser, {root, child, state:"Review"});
  await observer.expectConsistent({final:true});
  console.log("Parallel Merge passed: distinct run checkouts, Details and Changes badges, FIFO fast-forwards and removal.");
}

/** Three reported Merge failures retain the held child's checkout while its sibling integrates. */
export async function runParallelMergeHeldCase(context) {
  const {installation, stubs, campaign} = context;
  const {browser, workspaceDirectory} = installation;
  const {root, children} = campaign;
  const {changes, starts, statuses, observer} = await launchIsolatedCampaign(context, {held:true});
  stubs.release(starts[0].agent_run_id);
  const heldFacts = await waitForFacts(browser, children, (facts) => {
    const pipeline = facts.pipelines.find((row) => row.issueId === children[0].id);
    const failures = facts.attempts.filter((row) => row.pipelineRunId === pipeline?.id && row.status === "failed");
    return pipeline?.status === "held" && failures.length === 3;
  }, "Child did not hold at Merge after exactly three failed attempts");
  const heldPipeline = heldFacts.pipelines.find((row) => row.issueId === children[0].id);
  assert.equal(JSON.parse(heldPipeline.pipelineSnapshot).steps[heldPipeline.currentStepIndex].kind, "merge");
  await stubs.waitForCompletion(starts[0].agent_run_id, {timeoutMillis:60_000});
  stubs.release(starts[1].agent_run_id);
  await stubs.waitForStep(starts[1].agent_run_id, {phase:"Merge", attempt:1}, {timeoutMillis:60_000});
  await expectQueue(browser, root, [`-${children[1].sequence_id}`, "merging"]);
  stubs.releaseMerge(starts[1].agent_run_id, 1);
  await requireIntegrated(browser, children, children[1]);
  await stubs.waitForCompletion(starts[1].agent_run_id, {timeoutMillis:60_000});
  assert.equal(readFileSync(path.join(workspaceDirectory, changes[1].path), "utf8"), changes[1].contents);
  assert.equal(existsSync(path.join(workspaceDirectory, changes[0].path)), false, "Held child's commit leaked into the module checkout");
  await requireRemoved(browser, [children[1]], [statuses[1]]);
  assert.equal(existsSync(statuses[0].path), true, "Held Merge worktree was removed");
  await expectRunWorktreeDetails(browser, root, children[0], statuses[0]);
  const details = await browser.$('[data-testid="worktree-details"]');
  await details.waitUntil(async () => (await details.getText()).includes("Held at Merge"), {timeout:30_000});
  await click(await browser.$('aria/Open Changes'));
  const checkout = await browser.$('aria/Choose checkout');
  await checkout.waitUntil(async () => (await checkout.getText()).includes("Run"), {timeout:20_000});
  await expectRunWorktreeDetails(browser, root, children[0], statuses[0]);
  await click(await browser.$('//*[@data-testid="worktree-details"]//button[normalize-space()="Discard"]'));
  assert.equal(existsSync(statuses[0].path), true, "First Discard click removed the checkout before confirmation");
  await click(await browser.$('aria/Cancel'));
  assert.equal(existsSync(statuses[0].path), true, "Cancelled Discard removed the checkout");
  await click(await browser.$('//*[@data-testid="worktree-details"]//button[normalize-space()="Discard"]'));
  await click(await browser.$('aria/Yes, discard'));
  await requireRemoved(browser, children, statuses);
  await installation.waitForTmuxEmpty();
  await observer.expectConsistent({final:true});
  console.log("Held Merge passed: three failures, retained path and Open Changes, sibling integration, confirmed Discard.");
}
