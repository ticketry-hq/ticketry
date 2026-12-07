// Phase 3 probe: A″ two-step launch into a ticket worktree under a repo-root project.
// Usage: node p3-create.mjs <repoRoot> <worktree> <phase>   phase = run | cleanup
import fs from "node:fs";
import crypto from "node:crypto";
import { mint, tokens, http, connect, HOME } from "./p3rpc.mjs";
const [repo, wt, phase = "run"] = process.argv.slice(2);
const S = new URL("..", import.meta.url).pathname;
mint();
const out = {};
const show = (r) => ({ tag: r._tag, value: r.value ? JSON.stringify(r.value).slice(0, 200) : null, cause: r.cause ? JSON.stringify(r.cause).slice(0, 400) : null });
const SERVER = "ticketry-r901";
const snap = async (id) => {
  const s = await http("GET", `/api/orchestration/threads/${id}`);
  const pj = s.body?.projection ?? {}; const t = pj.thread ?? {};
  const msgs = (pj.messages ?? []);
  return { status: s.status, title: t.title, worktreePath: t.worktreePath, branch: t.branch, toolOverrides: t.toolOverrides, modelSelection: t.modelSelection, runtimeMode: t.runtimeMode,
    runs: (pj.runs ?? []).map((r) => ({ id: r.id, status: r.status })),
    requests: (pj.runtimeRequests ?? []).map((q) => ({ id: q.id, kind: q.kind, status: q.status, detail: JSON.stringify(q).slice(0, 300) })),
    lastAssistant: msgs.filter((m) => m.role === "assistant").map((m) => String(m.text ?? "").slice(0, 400)).slice(-2),
    userMessages: msgs.filter((m) => m.role === "user").length };
};
if (phase === "run") {
  const cred = crypto.randomBytes(16).toString("hex");
  tokens.cred = cred;
  out.credSha8 = crypto.createHash("sha256").update(cred).digest("hex").slice(0, 8);
  const admin = await connect("admin");
  out.settings = show(await admin.call("server.updateSettings", { patch: { continueThreadsAfterServerUpdate: false, mcpServers: { [SERVER]: { enabled: false, transport: { type: "stdio", command: "/opt/homebrew/bin/node", args: [S + "probes/identity-mcp.mjs", "r901"], env: [ { name: "PROBE_RUN_CREDENTIAL", value: cred, sensitive: true }, { name: "PROBE_OUT_DIR", value: S + "probe-out/p3", sensitive: false } ] } } } } }));
  admin.close();
  const projectId = "0d3a5c1e-0000-4000-8000-00000000p3aa".replace("p3aa", "03aa");
  out.project = (await http("POST", "/api/projects/mutate", { type: "project.create", commandId: crypto.randomUUID(), projectId, title: "p3-repo", workspaceRoot: repo, createWorkspaceRootIfMissing: false, defaultModelSelection: null })).status;
  const c = await connect("op");
  const create = { commandId: "p3-cmd-create-1", type: "thread.create", createdBy: "user", creationSource: "server", threadId: "p3-thread-1", projectId, title: "P3-1 · Probe stage", modelSelection: { instanceId: "claudeAgent", model: "claude-haiku-5-5", options: [{ id: "effort", value: "low" }] }, runtimeMode: "approval-required", interactionMode: "default", branch: "ticket/P3-1", worktreePath: wt, toolOverrides: { mcpServers: { [SERVER]: true } } };
  out.create = show(await c.call("orchestration.dispatchCommand", create));
  out.createResend = show(await c.call("orchestration.dispatchCommand", create));
  out.afterCreate = await snap("p3-thread-1");
  const text = `Do exactly two things. 1) Call the tool named whoami on the MCP server whose name starts with ticketry-r, once. 2) Then reply with exactly two lines: line 1 the credentialSha8 value it returned (or NONE), line 2 the absolute path of your working directory as stated in your environment information. Do not run shell commands.`;
  const dispatch = { commandId: "p3-cmd-msg-1", type: "message.dispatch", createdBy: "user", creationSource: "server", threadId: "p3-thread-1", attachments: [], messageId: "p3-msg-1", text, dispatchMode: { type: "start_immediately" } };
  out.dispatch = show(await c.call("orchestration.dispatchCommand", dispatch));
  out.timeline = [];
  let answered = 0;
  for (let i = 0; i < 60; i++) {
    await new Promise((r) => setTimeout(r, 3000));
    const s = await snap("p3-thread-1");
    out.timeline.push({ t: i * 3, runs: s.runs.map((r) => r.status).join(","), requests: s.requests.map((q) => `${q.kind}:${q.status}`).join(",") });
    const pendingReq = s.requests.find((q) => q.status === "pending");
    if (pendingReq && answered < 3) {
      out[`request${answered}`] = pendingReq;
      out[`respond${answered}`] = show(await c.call("orchestration.dispatchCommand", { type: "runtime-request.respond", commandId: `p3-cmd-respond-${answered}`, threadId: "p3-thread-1", requestId: pendingReq.id, decision: "accept" }));
      answered++;
      continue;
    }
    const last = s.runs[s.runs.length - 1];
    if (last && ["completed", "failed", "interrupted", "cancelled"].includes(last.status)) break;
  }
  out.final = await snap("p3-thread-1");
  out.identityFiles = fs.readdirSync(S + "probe-out/p3").map((f) => { const j = JSON.parse(fs.readFileSync(S + "probe-out/p3/" + f, "utf8")); return { f, cwdCanonical: j.cwdCanonical, credentialSha8: j.credentialSha8, threadVar: j.t3Variables?.T3CODE_THREAD_ID ?? null, parent: j.parentCommand }; });
  c.close();
} else {
  const c = await connect("op");
  out.overridesOff = show(await c.call("orchestration.dispatchCommand", { type: "thread.tool-overrides.set", commandId: "p3-cmd-tools-off-1", threadId: "p3-thread-1", toolOverrides: { mcpServers: { [SERVER]: false } } }));
  out.afterOff = await snap("p3-thread-1");
  c.close();
  const admin = await connect("admin");
  out.removeServer = show(await admin.call("server.updateSettings", { patch: { mcpServers: { [SERVER]: null } } }));
  admin.close();
}
console.log(JSON.stringify(out, null, 1));
process.exit(0);
