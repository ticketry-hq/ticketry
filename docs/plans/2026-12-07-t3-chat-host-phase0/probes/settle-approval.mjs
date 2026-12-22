// CDN-3657 pending-approval case against a disposable T3 sidecar.
import { connect, http, log } from "./t3rpc.mjs";

const repo = process.env.REPO;
if (!repo || !process.env.T3_BASE || !process.env.FRAMES_LOG) {
  throw new Error("Set REPO, T3_BASE and FRAMES_LOG for a disposable sidecar");
}
const projectId = "c3657000-0000-4000-8000-000000000002";
const threadId = "cdn3657-pending-approval";
const project = await http("POST", "/api/projects/mutate", {
  type: "project.create", commandId: "cdn3657-approval-project", projectId,
  title: "Pending approval probe", workspaceRoot: repo,
  createWorkspaceRootIfMissing: false, defaultModelSelection: null,
});
if (project.status !== 200) throw new Error("Could not create scratch project");

const client = await connect();
const dispatch = (type, fields = {}, commandId = `cdn3657-approval-${type}`) => client.call("orchestration.dispatchCommand", {
  type, commandId, threadId, ...fields,
});
async function requireSuccess(type, fields) {
  const reply = await dispatch(type, fields);
  if (reply._tag !== "Success") throw new Error(JSON.stringify(reply.cause));
}
async function snapshot() {
  const reply = await http("GET", `/api/orchestration/threads/${threadId}`);
  if (reply.status !== 200) throw new Error(`Snapshot returned ${reply.status}`);
  return reply.body.projection;
}

try {
  await requireSuccess("thread.create", {
    createdBy: "user", creationSource: "server", projectId,
    title: "Pending approval probe", modelSelection: { instanceId: "codex", model: "gpt-5.4" },
    runtimeMode: "approval-required", interactionMode: "default", branch: "main", worktreePath: repo,
  });
  await requireSuccess("message.dispatch", {
    createdBy: "user", creationSource: "server", attachments: [],
    messageId: "cdn3657-approval-message", text: "Offline fixture approval.",
    dispatchMode: { type: "start_immediately" },
  });

  let approval;
  const deadline = Date.now() + 15_000;
  while (Date.now() < deadline) {
    const { runtimeRequests, runs } = await snapshot();
    approval = runtimeRequests.find((request) => request.kind === "command" && request.status === "pending");
    if (approval || runs.some(({ status }) => status === "failed")) break;
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
  if (!approval) throw new Error("T3 did not project a pending approval");

  log("probe", { label: "p4-pending-approval-settle" });
  const reply = await dispatch("thread.settle");
  const error = reply.cause?.find(({ _tag }) => _tag === "Fail")?.error;
  if (reply._tag !== "Failure" ||
      error?._tag !== "OrchestrationV2DispatchCommandError" ||
      !error.detail.includes("is waiting on an approval or question")) {
    throw new Error(`Unexpected settle result: ${JSON.stringify(reply)}`);
  }
  const after = await snapshot();
  if (after.thread.settledAt !== null ||
      !after.runtimeRequests.some(({ id, status }) => id === approval.id && status === "pending")) {
    throw new Error("Refused settle changed settlement or the approval");
  }
  await requireSuccess("runtime-request.respond", { requestId: approval.id, decision: "decline" });
  let ready = false;
  const settleDeadline = Date.now() + 8_000;
  while (Date.now() < settleDeadline) {
    const { runtimeRequests, runs } = await snapshot();
    ready = runs.at(-1)?.status === "completed" &&
      !runtimeRequests.some(({ status }) => status === "pending");
    if (ready) break;
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
  if (!ready) throw new Error("Thread did not become idle after declining approval");

  log("probe", { label: "p4-retry-refused-command-id-when-idle" });
  const replay = await dispatch("thread.settle");
  if (replay._tag !== "Failure" ||
      !replay.cause?.find(({ _tag }) => _tag === "Fail")?.error.detail.includes("was previously rejected")) {
    throw new Error(`Expected refusal replay: ${JSON.stringify(replay)}`);
  }
  log("probe", { label: "p4-fresh-command-id-when-idle" });
  const fresh = await dispatch("thread.settle", {}, "cdn3657-approval-thread.settle-fresh");
  if (fresh._tag !== "Success") throw new Error(JSON.stringify(fresh.cause));
  if (!(await snapshot()).thread.settledAt) throw new Error("Fresh settle did not persist");
} finally {
  client.close();
}
