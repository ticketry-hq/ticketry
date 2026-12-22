import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { parentId as threadId, read, until, correlate, provider, tool, finish, trace } from "./evidence.mjs";
import { connect, http } from "./t3rpc.mjs";

setTimeout(() => {
  throw Error("Probe timed out");
}, 45000).unref();
const repo = process.env.REPO;
const projectId = "c4086000-0000-4000-8000-000000000002";
const descriptor = (await http("GET", "/.well-known/t3/environment")).body;
assert.equal(descriptor.serverVersion, "0.1.14");
assert.equal(descriptor.orchestrationProtocolVersion, 2);
assert.equal(descriptor.databaseMigration, 130);
assert.ok(descriptor.environmentId);
assert.equal(repo, process.cwd() + "/repo");
assert.match(repo, /^\/private\/tmp\/cdn4086\.[a-zA-Z0-9]+\/repo$/);
const modelSelection = { instanceId: "codex", model: "gpt-5.4" };
const creation = { createdBy: "user", creationSource: "server" };
const modes = { runtimeMode: "auto", interactionMode: "default" };
const project = await http("POST", "/api/projects/mutate", {
  type: "project.create",
  commandId: "project",
  projectId,
  title: "Delegation",
  workspaceRoot: repo,
  createWorkspaceRootIfMissing: false,
  defaultModelSelection: null,
});
assert.equal(project.status, 200);
const client = await connect();
const dispatch = (command) => client.call("orchestration.dispatchCommand", command);
async function send(command) {
  const reply = await dispatch(command);
  assert.equal(reply._tag, "Success", JSON.stringify(reply.cause));
  return reply.value;
}
async function rejected(command, pattern) {
  const reply = await dispatch(command);
  assert.equal(reply._tag, "Failure");
  const error = reply.cause.find((row) => row._tag === "Fail").error;
  assert.equal(error.commandId, command.commandId);
  assert.match(error.detail, pattern);
  console.log(error.detail);
}

function authorize(identity, parent, command) {
  assert.equal(identity.environmentId, descriptor.environmentId, "wrong environment");
  assert.equal(identity.threadId, parent.thread.id);
  assert.equal(command.parentThreadId, parent.thread.id);
  const active = parent.runs.filter((row) => row.status === "running");
  assert.equal(active.length, 1);
  assert.ok(active[0].rootNodeId);
  assert.equal(command.parentRunId, active[0].id);
  assert.equal(command.parentNodeId, active[0].rootNodeId);
  assert.equal(command.createdBy, "agent");
  assert.deepEqual(command.modelSelection, parent.thread.modelSelection);
  assert.equal(command.runtimeMode, parent.thread.runtimeMode, "mode outside fixture policy");
  assert.equal(command.interactionMode, parent.thread.interactionMode);
}

try {
  await send({
    type: "thread.create",
    commandId: "parent",
    threadId,
    projectId,
    ...creation,
    title: "Parent",
    modelSelection,
    ...modes,
    branch: "main",
    worktreePath: repo,
    toolOverrides: { mcpServers: { "ticketry-r1": true } },
  });
  await send({
    type: "message.dispatch",
    commandId: "start",
    threadId,
    ...creation,
    messageId: "parent-message",
    attachments: [],
    text: "Hold parent",
    dispatchMode: { type: "start_immediately" },
  });
  const run = await until(
    async () => (await read()).runs.find((r) => r.status === "running" && r.rootNodeId),
    "running parent",
  );
  // Supply attribution ourselves. WS overwrites the actor and adds no agent warning.
  const request = {
    type: "delegated_task.request",
    commandId: "act:/% #東京",
    createdBy: "agent",
    creationSource: "server",
    parentThreadId: threadId,
    parentRunId: run.id,
    parentNodeId: run.rootNodeId,
    completionWake: "always",
    task: "[Delegated by the parent agent in Ticketry] Shared fixture",
    modelSelection,
    ...modes,
  };
  await provider(threadId, repo, modelSelection.model);
  const before = await read();
  // Stand-in for the identity persisted with the Ticketry run grant.
  const identity = { environmentId: descriptor.environmentId, threadId };
  authorize(identity, before, request);
  assert.throws(
    () => authorize({ ...identity, environmentId: "foreign" }, before, request),
    /wrong environment/,
  );
  assert.throws(
    () => authorize(identity, before, { ...request, runtimeMode: "full-access" }),
    /mode outside/,
  );
  const denied = await tool("delegate_task", {
    task: "Disallowed mode",
    runtimeMode: "full-access",
    clientRequestId: "denied",
  });
  assert.equal(denied.denied, "runtime_mode_escalation_denied");
  console.log("Parent MCP rejected a broader child mode", denied.denied);
  assert.equal((await read()).subagents.length, 0);
  const ack = await send(request);
  assert.deepEqual(Object.keys(ack), ["sequence"]);
  assert.ok(Number.isInteger(ack.sequence));
  // Reuse a real pre-dispatch snapshot to withhold the parent projection.
  assert.equal(await correlate(request, before), null);
  assert.deepEqual(await send(request), ack);
  const resolve = (command) => until(async () => correlate(command, await read()), command.commandId);
  const first = await resolve(request);
  // Negative control for the existing Rust readers' raw string interpolation.
  const raw = await http("GET", "/api/orchestration/threads/" + first.task.childThreadId);
  assert.equal(raw.status, 404);
  assert.equal(raw.body.reason, "thread_not_found");
  const parent = await read();
  assert.equal(parent.subagents.length, 1);
  assert.equal(await correlate(request, parent, async () => null), null);
  const stale = structuredClone(parent);
  stale.subagents[0].childThreadId = null;
  assert.equal(await correlate(request, stale), null);
  const wrong = structuredClone(first.child);
  wrong.thread.forkedFrom.nodeId = "other";
  await assert.rejects(
    correlate(request, parent, async () => wrong),
    assert.AssertionError,
  );
  assert.equal(first.task.driver, "codex");
  assert.equal(first.child.thread.runtimeMode, modes.runtimeMode);
  assert.equal(first.child.thread.interactionMode, modes.interactionMode);
  assert.equal(first.child.thread.projectId, projectId);
  assert.equal(first.child.thread.providerInstanceId, modelSelection.instanceId);
  assert.equal(first.child.thread.worktreePath, repo);
  assert.deepEqual(first.child.thread.toolOverrides, before.thread.toolOverrides);
  assert.deepEqual(first.run.modelSelection, modelSelection);
  const shared = await provider(first.child.thread.id, repo, modelSelection.model);
  assert.equal(shared.input[0].text, request.task);
  console.log("Shared child", first.task.id, first.child.thread.id, "sequence", ack.sequence, "replayed");

  await rejected(
    { ...request, commandId: "unrelated", parentNodeId: first.run.rootNodeId },
    /not part of active run/,
  );
  const other = { ...request, commandId: "sibling" };
  authorize(identity, parent, other);
  // Discard the second launch's reply. Wait for its real projection before replay.
  const lost = await connect();
  lost.send({ _tag: "Request", id: "1", tag: "orchestration.dispatchCommand", payload: other, headers: [] });
  const sibling = await resolve(other).finally(() => lost.close());
  await send(other);
  await resolve(other);
  await provider(sibling.child.thread.id, repo, modelSelection.model);
  const cancel = await tool("task_cancel", { taskId: sibling.task.id });
  assert.equal(cancel.taskId, sibling.task.id);
  await until(
    async () => (await read(sibling.child.thread.id)).runs[0].status === "interrupted",
    "child interrupt",
  );
  await until(
    async () =>
      (await read()).subagents.find((row) => row.id === sibling.task.id)?.completionDelivery?.state ===
      "disposed",
    "disposed",
  );
  assert.equal((await read()).runs[0].status, "running");
  assert.equal((await read(first.child.thread.id)).runs[0].status, "running");
  assert.deepEqual(
    trace()
      .filter((r) => r.method === "turn/interrupt")
      .map((r) => r.id),
    [sibling.child.thread.id],
  );
  finish(first.child.thread.id);
  const result = await until(
    async () =>
      (await read()).subagents.find(
        (row) => row.id === first.task.id && row.completionDelivery?.state === "delivered",
      ),
    "parent delivery",
  );
  assert.equal(result.status, "completed");
  assert.equal(result.result, "CHILD_RESULT_4086");
  const steer = await until(
    () =>
      trace().find(
        (row) => row.id === threadId && row.method === "turn/steer" && row.input[0].text.includes(result.id),
      ),
    "parent steer",
  );
  assert.ok(steer.input[0].text.includes(result.childThreadId));
  assert.ok(steer.input[0].text.includes(result.result));
  assert.deepEqual(await send(request), ack);
  await resolve(request);
  console.log("Parent cancelled one active child and received the surviving child's result");

  const strategy = { type: "worktree", baseRef: "main", startFromOrigin: false };
  const deferred = { ...request, commandId: "deferred", workspaceStrategy: strategy };
  // Diagnostic only. This strategy does not start on the WS path in 0.1.14.
  await send(deferred);
  const pending = await resolve(deferred);
  assert.equal(pending.run.status, "preparing");
  assert.deepEqual(pending.run.workspacePreparation, strategy);
  const managed = await tool("delegate_task", {
    task: "Managed by T3",
    isolation: "worktree",
    clientRequestId: "managed",
  });
  const checkout = await until(async () => {
    const p = await read(managed.childThreadId);
    return p?.runs[0]?.status === "running" && p.thread.worktreePath;
  }, "T3 worktree");
  assert.notEqual(checkout, repo);
  assert.ok(checkout.startsWith(process.cwd() + "/home/worktrees/"));
  const git = (cwd, ...args) => execFileSync("git", args, { cwd, encoding: "utf8" }).trim();
  assert.equal(git(checkout, "rev-parse", "HEAD"), git(repo, "rev-parse", "HEAD"));
  assert.ok(
    git(repo, "worktree", "list", "--porcelain")
      .split("\n")
      .includes("worktree " + checkout),
  );
  const managedTurn = await provider(managed.childThreadId, checkout, modelSelection.model);
  assert.ok(managedTurn.input[0].text.includes("the agent in T3 thread"));
  const native = await read(managed.childThreadId);
  assert.equal(native.thread.createdBy, "agent");
  assert.equal(native.thread.forkedFrom.nodeId, managed.taskId);
  assert.equal(native.thread.lineage.parentThreadId, threadId);
  await rejected(
    {
      type: "prepared-run.retry",
      commandId: "retry",
      threadId: pending.child.thread.id,
      runId: pending.run.id,
    },
    /has no workspace preparation to retry/,
  );
  const stuck = await resolve(deferred);
  assert.equal(stuck.child.thread.worktreePath, null);
  assert.equal(stuck.run.status, "preparing");
  assert.ok(!trace().some((r) => r.id === stuck.child.thread.id));
  console.log("BLOCKER: only the MCP control started its managed checkout");
  for (const id of [managed.taskId, pending.task.id]) await tool("task_cancel", { taskId: id });
  await until(
    async () =>
      (await read()).subagents.every((t) => ["interrupted", "cancelled", "completed"].includes(t.status)),
    "cleanup",
  );

  await send({ type: "run.interrupt", threadId, commandId: "stop", runId: run.id });
  await until(
    () => trace().some((r) => r.id === threadId && r.method === "turn/interrupt"),
    "parent stopping",
  );
  await rejected({ ...request, commandId: "stopping" }, /is stopping/);
  finish(threadId);
  await until(async () => (await read()).runs[0].status === "interrupted", "parent stopped");
  await rejected({ ...request, commandId: "inactive" }, /is not active/);
  const final = await read();
  assert.equal(final.subagents.length, 4);
  assert.equal(final.subagents.filter((t) => t.id === result.id).length, 1);
  assert.equal(
    trace().filter((row) => row.id === first.child.thread.id && row.method === "turn/start").length,
    1,
  );
  assert.equal(
    trace().filter((row) => row.id === sibling.child.thread.id && row.method === "turn/start").length,
    1,
  );
  assert.equal(final.messages.filter((row) => row.text.includes("CHILD_RESULT_4086")).length, 1);
  console.log("CDN-4086 observations verified");
} finally {
  client.close();
}
