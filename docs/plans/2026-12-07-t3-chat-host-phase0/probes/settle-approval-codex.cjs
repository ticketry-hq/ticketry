#!/usr/bin/env node
// Offline Codex app-server fixture. It emits an approval request and runs no tools.
const { createInterface } = require("node:readline");

if (process.argv.includes("--version")) {
  console.log("codex-cli 0.156.1");
  process.exit(0);
}
if (!process.argv.includes("app-server")) process.exit(1);

const cwd = process.cwd();
const threadId = "fixture-codex-thread";
const turnId = "fixture-codex-turn";
const model = "gpt-5.4";
const send = (frame) => console.log(JSON.stringify(frame));
const thread = {
  id: threadId, sessionId: threadId, projectId: null, forkedFromId: null,
  preview: "", ephemeral: false, modelProvider: "openai", createdAt: 1782622440,
  updatedAt: 1782622440, status: { type: "idle" }, path: null, cwd,
  cliVersion: "0.156.1", source: "vscode", threadSource: null,
  agentNickname: null, agentRole: null, gitInfo: null, name: null, turns: [],
};

const turn = {
  id: turnId, items: [], itemsView: "notLoaded", status: "inProgress",
  error: null, startedAt: 1782622440, completedAt: null, durationMs: null,
};

createInterface({ input: process.stdin }).on("line", (line) => {
  const { id, method } = JSON.parse(line);
  if (id === "fixture-approval" && !method) {
    send({
      method: "turn/completed",
      params: { threadId, turn: { ...turn, status: "completed", completedAt: 1782622450 } },
    });
    return;
  }
  if (!method || id === undefined) return;
  const reply = (result) => send({ id, result });
  switch (method) {
    case "initialize":
      reply({
        userAgent: "codex/0.156.1", codexHome: process.env.CODEX_HOME,
        platformFamily: "unix", platformOs: "macos",
      });
      break;
    case "account/read":
      reply({ account: null, requiresOpenaiAuth: false });
      break;
    case "model/list":
    case "skills/list":
      reply({ data: [], nextCursor: null });
      break;
    case "config/read":
      reply({ config: {}, origins: {}, layers: [] });
      break;
    case "thread/start":
      reply({
        thread, model, modelProvider: "openai", serviceTier: null, cwd,
        instructionSources: [], approvalPolicy: "on-request", approvalsReviewer: "user",
        sandbox: { type: "workspaceWrite", writableRoots: [], networkAccess: false },
        reasoningEffort: "medium",
      });
      break;
    case "thread/unsubscribe":
      reply({ status: "unsubscribed" });
      break;
    case "turn/start":
      reply({ turn });
      send({
        id: "fixture-approval",
        method: "item/commandExecution/requestApproval",
        params: { threadId, turnId, itemId: "fixture-command", command: "pwd", startedAtMs: 0 },
      });
      break;
    default:
      send({ id, error: { code: -32601, message: `Fixture does not implement ${method}` } });
  }
});
