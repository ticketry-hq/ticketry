// CDN-3649: one accepted thread.metadata.update against t3@0.1.14 (no model turns).
// Run beside a scratch copy of t3rpc.mjs whose base dir is $PROBE_DIR (holding
// secret/session.json from `t3 auth session issue --json`), with T3_BASE,
// FRAMES_LOG and REPO (a git folder for the project) set. Output: frames/retitle.ndjson.
import { connect, http } from "./t3rpc.mjs";
const PROJECT = "c3649000-0000-4000-8000-000000000001";
const THREAD = "c3649-thread-1";
const out = {};
const show = (r) => ({ tag: r._tag, value: r.value ?? null, cause: r.cause ? JSON.stringify(r.cause).slice(0, 400) : null });
const title = async (id) => {
  const shell = await http("GET", "/api/orchestration/shell");
  const threads = shell.body?.threads ?? shell.body?.snapshot?.threads ?? [];
  const listed = threads.find((t) => t.id === id);
  return { listed: listed ? { title: listed.title, titleRenamed: listed.titleRenamed ?? null } : null };
};
out.project = (await http("POST", "/api/projects/mutate", {
  type: "project.create", commandId: "c3649-cmd-project", projectId: PROJECT, title: "repo",
  workspaceRoot: process.env.REPO, createWorkspaceRootIfMissing: false, defaultModelSelection: null,
})).status;
const c = await connect();
out.create = show(await c.call("orchestration.dispatchCommand", {
  commandId: "c3649-cmd-create", type: "thread.create", createdBy: "user", creationSource: "server",
  threadId: THREAD, projectId: PROJECT, title: "CDN-3649 · Spec",
  modelSelection: { instanceId: "claudeAgent", model: "claude-haiku-5-5" },
  runtimeMode: "auto", interactionMode: "default", branch: "main", worktreePath: process.env.REPO,
}));
out.before = await title(THREAD);
out.rename = show(await c.call("orchestration.dispatchCommand", {
  type: "thread.metadata.update", commandId: "c3649-cmd-retitle-1", threadId: THREAD,
  title: "CDN-3649 · Chat host can rename a live run's T3 thread · Implement",
}));
out.after = await title(THREAD);
out.unknownThread = show(await c.call("orchestration.dispatchCommand", {
  type: "thread.metadata.update", commandId: "c3649-cmd-retitle-2", threadId: "c3649-no-such-thread", title: "x",
}));
out.unknownType = show(await c.call("orchestration.dispatchCommand", {
  type: "thread.meta.update", commandId: "c3649-cmd-retitle-3", threadId: THREAD, title: "y",
}));
out.final = await title(THREAD);
console.log(JSON.stringify(out, null, 1));
c.close();
