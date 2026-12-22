// Scripted stand-in for `codex app-server --stdio`, driven by the SCRIPTED_PEER
// environment variable (JSON). It speaks the same newline-delimited JSON-RPC as
// the real server, including server-to-client requests, so relay tests run
// without a Codex account or network.
//
// Scenario fields:
//   surface        model-visible tool names reported in `additional_tools`
//   foreignThread  emit `thread/started` for a second thread during the turn
//   handoffs       `turnInputAccepted` items to commit before the tool calls
//   requests       server requests to send during the turn: [{ method, params }]
//   hang           ignore stdin close and `thread/realtime/stop` (dispose must kill)
import readline from "node:readline";

const scenario = JSON.parse(process.env.SCRIPTED_PEER ?? "{}");
const RELAY = "relay-thread-1";
const TURN = "relay-turn-1";
let nextServerId = 1000;
const awaiting = new Map();

const send = (obj) => process.stdout.write(JSON.stringify(obj) + "\n");
const notify = (method, params) => send({ method, params });
const ask = (method, params) =>
  new Promise((resolve) => {
    const id = nextServerId++;
    awaiting.set(id, resolve);
    send({ id, method, params });
  });

function surfaceItem(names) {
  const byNs = new Map();
  for (const n of names) {
    const [ns, name] = n.includes(".") ? n.split(".") : [null, n];
    if (!byNs.has(ns)) byNs.set(ns, []);
    byNs.get(ns).push({ type: "function", name });
  }
  const tools = [];
  for (const [ns, list] of byNs)
    ns ? tools.push({ type: "namespace", name: ns, tools: list }) : tools.push(...list);
  return { type: "additional_tools", tools };
}

async function runTurn() {
  notify("turn/started", { threadId: RELAY, turn: { id: TURN, status: "inProgress" } });
  notify("rawResponseItem/completed", {
    threadId: RELAY,
    turnId: TURN,
    item: surfaceItem(scenario.surface ?? ["functions.exec", "functions.wait"]),
  });
  if (scenario.foreignThread) notify("thread/started", { thread: { id: "foreign-thread-1" } });
  for (const h of scenario.handoffs ?? []) {
    notify("thread/realtime/item/completed", {
      threadId: RELAY,
      item: {
        id: `rt-${h.handoffId}`,
        realtimeSessionId: "rs-1",
        type: "turnInputAccepted",
        handoffId: h.handoffId,
        turnId: h.turnId ?? TURN,
        mode: h.mode ?? "start",
        sourceEventIds: h.sourceEventIds ?? ["evt-1"],
        inputItemId: "input-1",
        input: "redacted",
      },
    });
  }
  const replies = [];
  for (const r of scenario.requests ?? []) {
    const reply = await ask(r.method, {
      threadId: RELAY,
      turnId: TURN,
      callId: `call-${nextServerId}`,
      ...r.params,
    });
    replies.push({ method: r.method, tool: r.params?.tool, reply });
  }
  notify("scripted/replies", { replies });
  notify("turn/completed", { threadId: RELAY, turn: { id: TURN, status: "completed" } });
}

const handlers = {
  initialize: () => ({ userAgent: "scripted-codex-peer/0", codexHome: "/nonexistent" }),
  "thread/start": () => ({
    thread: { id: RELAY, ephemeral: true },
    model: "scripted",
    sandbox: { type: "readOnly", networkAccess: false },
    runtimeWorkspaceRoots: [],
  }),
  "turn/start": () => {
    setImmediate(runTurn);
    return { turn: { id: TURN, status: "inProgress" } };
  },
  "thread/realtime/stop": () => (scenario.hang ? undefined : {}),
};

readline.createInterface({ input: process.stdin }).on("line", (line) => {
  const msg = JSON.parse(line);
  if (msg.id !== undefined && !msg.method) {
    awaiting.get(msg.id)?.(msg.error ? { error: msg.error } : { result: msg.result });
    awaiting.delete(msg.id);
    return;
  }
  if (msg.id === undefined) return; // client notification, e.g. `initialized`
  const h = handlers[msg.method];
  if (!h) return send({ id: msg.id, error: { code: -32601, message: `scripted peer: ${msg.method}` } });
  const result = h(msg.params);
  if (result !== undefined) send({ id: msg.id, result });
});

process.stdin.on("end", () => {
  if (scenario.hang) setInterval(() => {}, 1 << 30);
  else process.exit(0);
});
