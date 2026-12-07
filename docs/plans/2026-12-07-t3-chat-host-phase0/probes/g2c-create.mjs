// Phase 0 review follow-up: idempotency and folder for A″'s thread.create path (no model turns).
// Usage: node g2c-create.mjs <phase>   phase = before | after-restart
import { connect, http, env } from "./t3rpc.mjs";
const phase = process.argv[2] ?? "before";
const WT = new URL("../wt-ticket", import.meta.url).pathname.replace(/\/$/, "");
const create = (commandId, extra = {}) => ({
  commandId, type: "thread.create", createdBy: "user", creationSource: "web",
  threadId: "g2c-create-1", projectId: env.projectId, title: "g2c create 1",
  modelSelection: { instanceId: "claudeAgent", model: "claude-haiku-5-5" },
  runtimeMode: "approval-required", interactionMode: "default",
  branch: "ticket/PROBE-1", worktreePath: WT,
  toolOverrides: { mcpServers: { "ticketry-r2": true } }, ...extra,
});
const g2launch = {
  commandId: "22222222-0000-4000-8000-000000000001", threadId: "11111111-0000-4000-8000-000000000001",
  projectId: "a39be8fd-2e3b-46d7-b462-258a348407f5", title: "PROBE-1 g2 11111111",
  modelSelection: { instanceId: "claudeAgent", model: "claude-haiku-5-5" },
  runtimeMode: "approval-required", interactionMode: "default", workspaceStrategy: { type: "root" },
  initialMessage: { messageId: "33333333-0000-4000-8000-000000000001", text: "Reply with exactly the word PONG and nothing else. Do not use any tools.", attachments: [] },
};
const out = {};
const c = await connect();
const show = (r) => ({ tag: r._tag, value: r.value ?? null, cause: r.cause ? JSON.stringify(r.cause).slice(0, 300) : null });
const runsOf = async (id) => {
  const s = await http("GET", `/api/orchestration/threads/${id}`);
  const pj = s.body?.projection ?? {}; const t = pj.thread;
  return { status: s.status, worktreePath: t?.worktreePath, branch: t?.branch, toolOverrides: t?.toolOverrides,
    runs: (pj.runs ?? []).map((r) => ({ id: String(r.id ?? r.runId).slice(0, 12), status: r.status, cont: r.restartContinuationOfRunId ?? null })), userMessages: (pj.messages ?? []).filter((m) => m.role === "user").length, title: t?.title, seq: s.body?.snapshotSequence };
};
if (phase === "before") {
  out.create1 = show(await c.call("orchestration.dispatchCommand", create("cmd-g2c-0001")));
  out.createResendSame = show(await c.call("orchestration.dispatchCommand", create("cmd-g2c-0001")));
  out.createResendSameCmdNewTitle = show(await c.call("orchestration.dispatchCommand", create("cmd-g2c-0001", { title: "DIFFERENT" })));
  out.createNewCmdSameThread = show(await c.call("orchestration.dispatchCommand", create("cmd-g2c-0002")));
  out.snapshot = await runsOf("g2c-create-1");
} else {
  out.createResendAfterRestart = show(await c.call("orchestration.dispatchCommand", create("cmd-g2c-0001")));
  out.snapshot = await runsOf("g2c-create-1");
  out.g2BeforeResend = await runsOf("11111111-0000-4000-8000-000000000001");
  out.g2LaunchResendAfterRestart = show(await c.call("orchestration.launchThread", g2launch));
  await new Promise((r) => setTimeout(r, 4000));
  out.g2AfterResend = await runsOf("11111111-0000-4000-8000-000000000001");
}
console.log(JSON.stringify(out, null, 1));
c.close();
