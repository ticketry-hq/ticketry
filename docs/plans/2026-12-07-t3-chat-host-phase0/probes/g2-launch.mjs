// G2: launch with pre-chosen ids; resend identical; summarise.
import { connect, http, env } from "./t3rpc.mjs";
const [threadId, commandId, messageId, provider, model] = process.argv.slice(2);
const req = {
  commandId, threadId, projectId: env.projectId,
  title: `PROBE-1 g2 ${threadId.slice(0, 8)}`,
  modelSelection: { instanceId: provider, model },
  runtimeMode: "approval-required", interactionMode: "default",
  workspaceStrategy: { type: "root" },
  initialMessage: { messageId, text: "Reply with exactly the word PONG and nothing else. Do not use any tools.", attachments: [] },
};
const c = await connect();
const mode = process.env.MODE ?? "twice";
if (mode === "kill") {
  c.send({ _tag: "Request", id: "1", tag: "orchestration.launchThread", payload: req, headers: [] });
  // exit immediately after the frame is flushed, before reading any reply
  setTimeout(() => process.exit(0), 5);
} else {
  const a = await c.call("orchestration.launchThread", req);
  console.log("first:", a._tag, a.value?.threadId, "resumed=", a.value?.resumed, "seq=", a.value?.sequence);
  if (mode === "twice") {
    const b = await c.call("orchestration.launchThread", req);
    console.log("second:", b._tag, b.value?.threadId, "resumed=", b.value?.resumed, "seq=", b.value?.sequence, b._tag === "Failure" ? JSON.stringify(b.cause).slice(0, 400) : "");
  }
  c.close();
}
