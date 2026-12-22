import assert from "node:assert/strict";
import fs from "node:fs";
import { setTimeout as delay } from "node:timers/promises";
import { http } from "./t3rpc.mjs";

export const parentId = "parent-4086";
export const trace = () => {
  if (!fs.existsSync("trace")) return [];
  const records = fs.readFileSync("trace", "utf8").trim().split("\n").map(JSON.parse);
  const failure = records.find((row) => row.error);
  if (failure) throw Error(failure.error);
  return records;
};

export async function until(get, label) {
  for (let attempt = 0; attempt < 120; attempt++) {
    const value = await get();
    if (value) return value;
    await delay(100);
  }
  throw Error("Timed out waiting for " + label);
}

export async function read(id = parentId) {
  // The path segment needs its own encoding, including any literal percent signs.
  const reply = await http("GET", "/api/orchestration/threads/" + encodeURIComponent(id));
  if (reply.status === 404 && reply.body.reason === "thread_not_found") return null;
  assert.equal(reply.status, 200);
  assert.equal(reply.body.projection.thread.id, id);
  return reply.body.projection;
}

function taskId(command) {
  return "node:delegated-task:" + encodeURIComponent(command.commandId);
}

// Only the pinned allocator is expected to produce these IDs. Never open
// the derived route without both the parent evidence and the reverse link.
export async function correlate(command, parent, lookup = read) {
  const suffix = "delegated-task:" + encodeURIComponent(command.commandId);
  assert.equal(parent.thread.id, command.parentThreadId);
  const matches = parent.subagents.filter((row) => row.id === taskId(command));
  if (!matches.length) return null;
  assert.equal(matches.length, 1);
  const [task] = matches;
  assert.equal(task.origin, "app_owned");
  assert.equal(task.providerInstanceId, command.modelSelection.instanceId);
  assert.deepEqual(task.modelSelection, command.modelSelection);
  assert.equal(task.threadId, command.parentThreadId);
  assert.equal(task.runId, command.parentRunId);
  assert.equal(task.parentNodeId, command.parentNodeId);
  if (task.childThreadId == null) return null;
  assert.equal(task.childThreadId, "thread:" + suffix);
  const child = await lookup(task.childThreadId);
  if (!child) return null;
  assert.equal(child.thread.id, task.childThreadId);
  assert.equal(child.thread.projectId, parent.thread.projectId);
  assert.equal(child.thread.lineage.parentThreadId, parent.thread.id);
  assert.equal(child.thread.lineage.relationshipToParent, "subagent");
  assert.deepEqual(child.thread.forkedFrom, { type: "node", nodeId: task.id });
  const spawn = child.contextTransfers.find(
    (row) =>
      row.type === "subagent_spawn" &&
      row.sourceThreadId === parent.thread.id &&
      row.targetThreadId === child.thread.id,
  );
  if (!spawn?.targetRunId || !child.messages.length || !child.runs.length) return null;
  const run = child.runs.find((row) => row.id === spawn.targetRunId);
  assert.ok(run);
  assert.equal(run.userMessageId, "message:" + suffix);
  const prompts = child.messages.filter((row) => row.role === "user");
  assert.equal(prompts.length, 1);
  assert.equal(prompts[0].senderThreadId, parent.thread.id);
  assert.equal(prompts[0].runId, run.id);
  assert.equal(prompts[0].id, run.userMessageId);
  assert.equal(prompts[0].text, command.task);
  assert.equal(child.runs.length, 1);
  for (const record of [task, child.thread, prompts[0]]) assert.equal(record.createdBy, "user");
  return { task, child, run };
}

export async function provider(id, cwd, model) {
  const turn = await until(
    () => trace().find((row) => row.id === id && row.method === "turn/start"),
    "provider " + id,
  );
  const start = trace().find((row) => row.id === id && row.method === "thread/start");
  assert.deepEqual(start.servers.sort(), [
    "mcp_servers.t3-code",
    "mcp_servers.t3-code-direct",
    "mcp_servers.ticketry-r1",
  ]);
  assert.equal(start.inherited, true);
  for (const request of [start, turn]) {
    assert.equal(request.cwd, cwd);
    assert.equal(request.model, model);
  }
  assert.equal(turn.sandboxPolicy.type, "workspaceWrite");
  assert.equal(turn.approvalPolicy, "on-request");
  assert.equal(turn.approvalsReviewer, "auto_review");
  return turn;
}

export async function tool(name, args) {
  const offset = trace().length;
  fs.writeFileSync("next", JSON.stringify({ name, arguments: args }));
  fs.renameSync("next", parentId + ".tool");
  return until(
    () =>
      trace()
        .slice(offset)
        .find((r) => r.method === name)?.result,
    name,
  );
}

export function finish(id) {
  fs.writeFileSync(encodeURIComponent(id) + ".finish", "");
}
