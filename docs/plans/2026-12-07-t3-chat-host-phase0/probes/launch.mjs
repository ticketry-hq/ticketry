// launch.mjs <threadId> <provider> <model> <runtimeMode> <prompt> [workspaceStrategyJSON]
import { connect, env } from "./t3rpc.mjs";
const [threadId, provider, model, runtimeMode, text, ws] = process.argv.slice(2);
const c = await connect();
const r = await c.call("orchestration.launchThread", {
  commandId: `cmd-${threadId}`, threadId, projectId: process.env.T3_PROJECT_ID ?? env.projectId,
  title: process.env.TITLE ?? `PROBE ${threadId}`,
  modelSelection: { instanceId: provider, model },
  runtimeMode, interactionMode: "default",
  workspaceStrategy: ws ? JSON.parse(ws) : { type: "root" },
  initialMessage: { messageId: `msg-${threadId}`, text, attachments: [] },
});
console.log(r._tag, r._tag === "Success" ? `resumed=${r.value.resumed} seq=${r.value.sequence}` : JSON.stringify(r.cause).slice(0, 600));
c.close();
