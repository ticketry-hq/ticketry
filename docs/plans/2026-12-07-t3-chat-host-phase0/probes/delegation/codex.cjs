#!/usr/bin/env node
const fs = require("node:fs");
const root = require("node:path").dirname(__dirname);
const trace = (x) => fs.appendFileSync(root + "/trace", JSON.stringify({ pid: process.pid, ...x }) + "\n");
const { createInterface } = require("node:readline");

if (process.argv.includes("--version")) {
  console.log("codex-cli 0.156.1");
  process.exit(0);
}
if (!process.argv.includes("app-server")) process.exit(1);

// Exercise the run server as configured by T3, with an inert identity tool.
function whoami(grant, cwd) {
  if (!grant || grant.enabled === false || grant.env?.TICKETRY_MCP_AUTHORIZATION !== "fixture-only")
    return false;
  const frames = [
    {
      method: "initialize",
      id: 1,
      params: {
        protocolVersion: "2025-06-18",
        clientInfo: { name: "fixture", version: "1" },
        capabilities: {},
      },
    },
    { method: "notifications/initialized" },
    { method: "tools/call", id: 2, params: { name: "whoami", arguments: {} } },
  ];
  const output = require("node:child_process").execFileSync(grant.command, grant.args, {
    cwd,
    env: { ...grant.env, PATH: process.env.PATH },
    encoding: "utf8",
    timeout: 3000,
    input: frames.map((frame) => JSON.stringify({ jsonrpc: "2.0", ...frame })).join("\n") + "\n",
  });
  const result = JSON.parse(output.trim().split("\n").at(-1)).result;
  return JSON.parse(result.content[0].text).cwdCanonical === cwd;
}

const sessions = new Map();
const model = "gpt-5.4";
const send = (frame) => console.log(JSON.stringify(frame));
const thread = {
  projectId: null,
  forkedFromId: null,
  preview: "",
  ephemeral: false,
  modelProvider: "openai",
  createdAt: 1782622440,
  updatedAt: 1782622440,
  status: { type: "idle" },
  path: null,
  cliVersion: "0.156.1",
  source: "vscode",
  threadSource: null,
  agentNickname: null,
  agentRole: null,
  gitInfo: null,
  name: null,
  turns: [],
};

const turn = {
  items: [],
  itemsView: "notLoaded",
  status: "inProgress",
  error: null,
  startedAt: 1782622440,
  completedAt: null,
  durationMs: null,
};

createInterface({ input: process.stdin }).on("line", (line) => {
  const { id, method, params } = JSON.parse(line);
  const session = sessions.get(params?.threadId);
  if (method === "turn/steer" || method === "thread/inject_items") {
    trace({ method, id: session?.id, input: params.input ?? params.items });
  }
  if (!method || id === undefined) return;
  const reply = (result) => send({ id, result });
  switch (method) {
    case "initialize":
      reply({
        userAgent: "codex/0.156.1",
        codexHome: process.env.CODEX_HOME,
        platformFamily: "unix",
        platformOs: "macos",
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
    case "thread/start": {
      const { config, cwd } = params;
      const threadId = crypto.randomUUID();
      const id = config["shell_environment_policy.set.T3CODE_THREAD_ID"];
      const grant = config["mcp_servers.ticketry-r1"];
      sessions.set(threadId, {
        id,
        direct: config["mcp_servers.t3-code-direct"],
        mcp: config["mcp_servers.t3-code"],
        // CDN-4087: the run's own Ticketry server, exactly as T3 configured it.
        ticketry: Object.entries(config).find(([key]) => /^mcp_servers\.ticketry-r\d+$/.test(key))?.[1],
        cwd,
      });
      trace({
        method,
        id,
        cwd,
        model: params.model,
        servers: Object.keys(config).filter((k) => k.startsWith("mcp_servers.")),
        inherited: whoami(grant, cwd),
      });
      reply({
        thread: { ...thread, cwd, id: threadId, sessionId: threadId },
        model: params.model ?? model,
        modelProvider: "openai",
        serviceTier: null,
        cwd,
        instructionSources: [],
        approvalPolicy: "on-request",
        approvalsReviewer: "user",
        sandbox: { type: "workspaceWrite", writableRoots: [], networkAccess: false },
        reasoningEffort: "medium",
      });
      break;
    }
    case "thread/unsubscribe":
      reply({ status: "unsubscribed" });
      break;
    case "thread/archive":
    case "thread/name/set":
      reply({});
      break;
    case "turn/start": {
      const { threadId, input, model, cwd, approvalPolicy, approvalsReviewer, sandboxPolicy } = params;
      const active = { ...turn, id: crypto.randomUUID() };
      session.active = active;
      trace({ method, id: session.id, input, model, cwd, approvalPolicy, approvalsReviewer, sandboxPolicy });
      reply({ turn: active });
      send({ method: "turn/started", params: { threadId, turn: active } });
      break;
    }
    case "turn/steer":
      reply({ turnId: session.active.id });
      break;
    case "turn/interrupt":
      trace({ method, id: session.id });
      if (session.id === "parent-4086") {
        // Hold the parent in Stop until the probe has tried a late launch.
        session.release = () => {
          reply({});
          complete(params.threadId, session, "interrupted");
        };
      } else {
        reply({});
        complete(params.threadId, session, "interrupted");
      }
      break;
    default:
      send({ id, error: { code: -32601, message: `Fixture does not implement ${method}` } });
  }
});

function complete(threadId, session, status) {
  const turn = session.active;
  if (!turn) return;
  session.active = null;
  if (status === "completed") {
    const item = {
      type: "agentMessage",
      id: crypto.randomUUID(),
      text: "CHILD_RESULT_4086",
      phase: "final_answer",
    };
    send({
      method: "item/started",
      params: { threadId, turnId: turn.id, startedAtMs: Date.now(), item: { ...item, text: "" } },
    });
    send({
      method: "item/completed",
      params: { threadId, turnId: turn.id, completedAtMs: Date.now(), item },
    });
  }
  send({
    method: "turn/completed",
    params: { threadId, turn: { ...turn, status, completedAt: 1782622450 } },
  });
}

// The fixture controls provider timing. T3 owns orchestration and cancellation.
const timer = setInterval(() => {
  for (const [threadId, session] of sessions) {
    if (!session.active) continue;
    const file = root + "/" + encodeURIComponent(session.id);
    if (fs.existsSync(file + ".finish")) {
      fs.unlinkSync(file + ".finish");
      if (session.release) session.release();
      else complete(threadId, session, "completed");
    }
    if (fs.existsSync(file + ".tool")) {
      const action = JSON.parse(fs.readFileSync(file + ".tool", "utf8"));
      fs.unlinkSync(file + ".tool");
      const { ticketry, ...call } = action;
      const called = ticketry
        ? callTicketry(session, call)
        : callTool(action.name === "delegate_task" ? session.direct : session.mcp, call);
      called.catch((error) => trace({ error: error.message }));
    }
  }
}, 50);
timer.unref();

// One call through the run's stdio server, with the credential T3 passed on.
// Only the answer is traced, never the server's environment.
async function callTicketry(session, action) {
  const server = session.ticketry;
  if (!server || server.enabled === false) throw Error("T3 configured no Ticketry run server");
  const child = require("node:child_process").spawn(server.command, server.args ?? [], {
    cwd: session.cwd,
    env: { ...server.env, PATH: process.env.PATH, HOME: process.env.HOME },
    stdio: ["pipe", "pipe", "ignore"],
  });
  const write = (frame) => child.stdin.write(JSON.stringify({ jsonrpc: "2.0", ...frame }) + "\n");
  const deadline = setTimeout(() => child.kill(), 30000);
  try {
    write({
      id: 1,
      method: "initialize",
      params: {
        protocolVersion: "2025-06-18",
        capabilities: {},
        clientInfo: { name: "fixture", version: "1" },
      },
    });
    for await (const line of createInterface({ input: child.stdout })) {
      const frame = JSON.parse(line);
      if (frame.id === 1) {
        write({ method: "notifications/initialized" });
        write({ id: 2, method: "tools/call", params: action });
      }
      if (frame.id !== 2) continue;
      if (frame.error) throw Error(JSON.stringify(frame.error).slice(0, 400));
      trace({ method: action.name, caller: session.id, result: JSON.parse(frame.result.content[0].text) });
      return;
    }
    throw Error("the Ticketry run server closed without an answer");
  } finally {
    clearTimeout(deadline);
    child.kill();
  }
}

async function callTool(mcp, action) {
  const headers = {
    ...mcp.http_headers,
    "Content-Type": "application/json",
    Accept: "application/json, text/event-stream",
  };
  const rpc = async (method, params, id) => {
    const response = await fetch(mcp.url, {
      method: "POST",
      headers,
      body: JSON.stringify({ jsonrpc: "2.0", method, params, id }),
    });
    if (response.headers.has("mcp-session-id"))
      headers["mcp-session-id"] = response.headers.get("mcp-session-id");
    const raw = await response.text();
    if (!response.ok) throw Error(method + " " + response.status + " " + raw.slice(0, 200));
    if (id === undefined) return;
    const result = JSON.parse(raw.startsWith("event:") ? raw.split("data:")[1] : raw);
    if (result.error || result.result.isError) {
      if (JSON.stringify(result).includes("runtime_mode_escalation_denied")) {
        return { content: [{ text: JSON.stringify({ denied: "runtime_mode_escalation_denied" }) }] };
      }
      throw Error(JSON.stringify(result).slice(0, 400));
    }
    return result.result;
  };
  await rpc(
    "initialize",
    { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "fixture", version: "1" } },
    1,
  );
  await rpc("notifications/initialized", {});
  const result = await rpc("tools/call", action, 2);
  trace({ method: action.name, result: JSON.parse(result.content[0].text) });
}
