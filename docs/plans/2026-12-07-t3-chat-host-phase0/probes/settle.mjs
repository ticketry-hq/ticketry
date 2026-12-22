// CDN-3657 scratch-sidecar protocol probe. See the Phase 0 README.
import { connect, http, log } from "./t3rpc.mjs";

const projectId = "c3657000-0000-4000-8000-000000000001";
const repo = process.env.REPO;
if (!repo || !process.env.T3_BASE || !process.env.FRAMES_LOG) {
  throw new Error("Set REPO, T3_BASE and FRAMES_LOG for a disposable sidecar");
}

const project = await http("POST", "/api/projects/mutate", {
  type: "project.create",
  commandId: "cdn3657-project",
  projectId,
  title: "Settle probe",
  workspaceRoot: repo,
  createWorkspaceRootIfMissing: false,
  defaultModelSelection: null,
});
if (project.status !== 200) throw new Error("Could not create scratch project");

const client = await connect();
const dispatch = (threadId, type, label, fields = {}) => {
  log("probe", { label });
  return client.call("orchestration.dispatchCommand", {
    type, commandId: `cdn3657-${label}`, threadId, ...fields,
  });
};
function requireSuccess(reply) {
  if (reply._tag !== "Success") throw new Error(JSON.stringify(reply.cause));
}
function create(threadId, fields = {}) {
  return dispatch(threadId, "thread.create", `create-${threadId}`, {
    createdBy: "user",
    creationSource: "server",
    projectId,
    title: threadId,
    modelSelection: { instanceId: "claudeAgent", model: "claude-haiku-5-5" },
    runtimeMode: "approval-required",
    interactionMode: "default",
    branch: "main",
    worktreePath: repo,
    ...fields,
  });
}
async function snapshot(threadId, label) {
  log("probe", { label });
  const reply = await http("GET", `/api/orchestration/threads/${threadId}`);
  if (reply.status !== 200) throw new Error(`Snapshot returned ${reply.status}`);
  const { thread, runs, runtimeRequests } = reply.body.projection;
  console.log(JSON.stringify({
    label,
    settledOverride: thread.settledOverride,
    settledAt: thread.settledAt,
    unsettledAt: thread.unsettledAt,
    archivedAt: thread.archivedAt,
    runs: runs.map(({ id, status }) => ({ id, status })),
  }));
  return { thread, runs, runtimeRequests };
}
async function command(threadId, type, label, fields) {
  const reply = await dispatch(threadId, type, label, fields);
  console.log(JSON.stringify({ label, reply }));
  return reply;
}

const idle = "cdn3657-idle";
const archived = "cdn3657-archived";
const auto = "cdn3657-auto";
const parent = "cdn3657-parent";
const child = "cdn3657-side-chat";
function message(threadId, label, mode = "start_immediately") {
  return command(threadId, "message.dispatch", label, {
    createdBy: "user",
    creationSource: "server",
    attachments: [],
    messageId: `cdn3657-${label}-message`,
    text: "Scratch probe. No real provider account is configured.",
    dispatchMode: { type: mode },
  });
}
try {
  requireSuccess(await create(idle));
  await snapshot(idle, "p3-before");
  await command(idle, "thread.unsettle", "p3-never-settled", { reason: "user" });
  await snapshot(idle, "p3-after");

  requireSuccess(await command(idle, "thread.settle", "p1-settle"));
  await snapshot(idle, "p1-first-read");
  requireSuccess(await command(idle, "thread.settle", "p1-settle"));
  await snapshot(idle, "p5-duplicate-read");

  requireSuccess(await command(idle, "thread.metadata.update", "p7-rename", {
    title: "Renamed after settling",
  }));
  await snapshot(idle, "p7-after-rename");

  requireSuccess(await command(idle, "thread.unsettle", "p2-unsettle", { reason: "user" }));
  await snapshot(idle, "p2-first-read");

  requireSuccess(await create(archived));
  requireSuccess(await command(archived, "thread.archive", "p4-archive"));
  await command(archived, "thread.settle", "p4-archived-settle");
  await command(archived, "thread.unsettle", "p4-archived-unsettle", { reason: "user" });

  requireSuccess(await command(idle, "thread.settle", "p7-settle-before-message"));
  requireSuccess(await message(idle, "p7-message"));
  const afterMessage = await snapshot(idle, "p7-after-message");
  const run = afterMessage.runs.at(-1);
  await command(idle, "thread.settle", "p4-running");
  requireSuccess(await message(idle, "p4-queue-message", "queue_after_active"));
  await command(idle, "run.interrupt", "p4-hold-queue", {
    runId: run.id,
    reason: "scratch probe",
    holdQueue: true,
  });
  await snapshot(idle, "p4-after-interrupt");
  await command(idle, "thread.settle", "p4-held-queue");
  await command(idle, "thread.settle", "p6-stale-run", { expectedLatestRunId: run.id });

  requireSuccess(await create(auto));
  await command(auto, "thread.auto-settle", "p8-apply-auto-settlement", {
    snapshotAt: new Date().toISOString(),
  });
  await snapshot(auto, "p8-after-auto");
  const latestRun = (await snapshot(idle, "p7-before-final-settle")).runs.at(-1);
  if (latestRun?.status === "queued") {
    await command(idle, "queued-run.cancel", "p7-cancel-queued", { runId: latestRun.id });
  }
  const interruptTarget = await command(idle, "thread.settle", "p7-settle-before-interrupt");
  if (interruptTarget._tag === "Success") {
    await command(idle, "run.interrupt", "p7-interrupt-settled", { runId: run.id, reason: "scratch probe" });
    await snapshot(idle, "p7-after-interrupt");
  }

  requireSuccess(await create(parent));
  const fork = await command(child, "thread.fork", "p10-create-side-chat", {
    createdBy: "user",
    creationSource: "server",
    sourceThreadId: parent,
    targetThreadId: child,
    sourcePoint: { type: "latest_stable" },
    sideChat: true,
  });
  if (fork._tag === "Success") {
    requireSuccess(await message(child, "p10-start-child"));
    await snapshot(child, "p10-child-before");
    await command(parent, "thread.settle", "p10-settle-parent");
    await snapshot(child, "p10-child-after");
    await snapshot(parent, "p10-parent-after");
    log("probe", { label: "p10-shell-after" });
    await http("GET", "/api/orchestration/shell");
  }
} finally {
  client.close();
}
