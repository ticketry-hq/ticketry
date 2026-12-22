// seed.mjs <provider claudeAgent|codex> <model> -> creates project (once) and a disposable thread with a two-option proposal.
import fs from "node:fs";
import crypto from "node:crypto";
import { t3Client } from "./t3client.mjs";
import { stateDir, T3_BASE } from "./stateDir.mjs";
const S = stateDir();
const t3 = t3Client({ base: T3_BASE, sessionFile: S + "session.json" });
const [provider, model] = process.argv.slice(2);
let projectId;
try {
  projectId = fs.readFileSync(S + "project-id", "utf8").trim();
} catch {}
if (!projectId) {
  projectId = crypto.randomUUID();
  const r = await t3.http("POST", "/api/projects/mutate", {
    type: "project.create",
    commandId: crypto.randomUUID(),
    projectId,
    title: "voice-probe",
    workspaceRoot: S + "repo",
  });
  if (r.status >= 300) {
    console.log("project.create", r.status);
    process.exit(1);
  }
  fs.writeFileSync(S + "project-id", projectId);
}
const threadId = crypto.randomUUID();
const c = await t3.connect();
const r = await c.call("orchestration.launchThread", {
  commandId: crypto.randomUUID(),
  threadId,
  projectId,
  title: `voice probe ${provider}`,
  modelSelection: { instanceId: provider, model },
  runtimeMode: "approval-required",
  interactionMode: "default",
  workspaceStrategy: { type: "root" },
  initialMessage: {
    messageId: crypto.randomUUID(),
    attachments: [],
    text: "Do not use tools or edit anything. I propose two names for a greeting file. Option A is hello.md. Option B is greeting.txt. Confirm both options in one sentence and wait.",
  },
});
console.log(
  r._tag,
  r._tag === "Success" ? JSON.stringify({ threadId, seq: r.value.sequence }) : "launch refused",
);
c.close();
if (r._tag !== "Success") process.exitCode = 1;
else fs.writeFileSync(S + "thread-" + threadId, provider, { mode: 0o600 });
