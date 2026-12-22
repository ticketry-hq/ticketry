// The relay boundary over a real stdio JSON-RPC connection to the scripted
// Codex peer: allowed tools, isolation failures, unexpected server requests,
// redaction and disposal of a hung server. Run: node --test tests/
import test from "node:test";
import assert from "node:assert/strict";
import { fileURLToPath } from "node:url";
import { CodexRelayConnection } from "../codexRelay.mjs";
import { VoiceCall } from "../callCoordinator.mjs";
import { relayServerRequestHandler, relayObserver } from "../relayPolicy.mjs";
import { fakeT3Host } from "./fakeT3Host.mjs";

const PEER = fileURLToPath(new URL("./scriptedCodexPeer.mjs", import.meta.url));
const REQUEST_TEXT = "Please explain why option B is better.";

async function runTurn(scenario) {
  process.env.SCRIPTED_PEER = JSON.stringify(scenario);
  const host = fakeT3Host();
  const call = new VoiceCall({
    t3: host,
    endpoint: "fake://t3",
    environmentId: "env-1",
    threadId: host.threadId,
    viewLabel: "test",
    generation: 1,
    handoffWaitMs: 100,
    dispatchTimeoutMs: 100,
  });
  const steps = [];
  const violations = [];
  const onStep = (name, data) => steps.push({ name, ...data });
  const onViolation = (why) => violations.push(why);
  const { observe, report } = relayObserver(call, { onStep, onViolation });
  let replies = null;
  let done;
  const completed = new Promise((r) => (done = r));
  const conn = new CodexRelayConnection({
    command: [process.execPath, PEER],
    onServerRequest: relayServerRequestHandler(call, { onStep, onViolation }),
    onNotification: (m, p) => {
      observe(m, p);
      if (m === "scripted/replies") replies = p.replies;
      if (m === "turn/completed") done();
    },
  });
  try {
    await conn.initialize();
    const relay = await conn.request("thread/start", {}, 5000);
    call.relayThreadId = relay.thread.id;
    call.state = "connected";
    await conn.request("turn/start", { threadId: relay.thread.id, input: [] }, 5000);
    await completed;
  } finally {
    await conn.dispose(500);
  }
  return { host, call, steps, violations, report, replies, conn };
}

const sendRequest = {
  method: "item/tool/call",
  params: { tool: "send_user_request", arguments: { text: REQUEST_TEXT } },
};
const readRequest = { method: "item/tool/call", params: { tool: "read_conversation", arguments: {} } };

test("allowed tools: bound read and a send bound to a committed delegation", async () => {
  const r = await runTurn({ handoffs: [{ handoffId: "h-1" }], requests: [readRequest, sendRequest] });
  assert.deepEqual(r.violations, []);
  assert.equal(r.call.state, "connected");
  assert.equal(r.replies[0].reply.result.success, true);
  assert.match(r.replies[0].reply.result.contentItems[0].text, /\[T3 assistant message · item item-a1\]/);
  assert.equal(r.replies[1].reply.result.success, true);
  assert.equal(r.host.dispatched.length, 1);
  assert.equal(r.host.dispatched[0].text, REQUEST_TEXT);
  assert.deepEqual(r.report.surfaces, ["functions.exec,functions.wait"]);
});

test("without a committed delegation the send is refused in the tool result", async () => {
  const r = await runTurn({ requests: [sendRequest] });
  assert.equal(r.replies[0].reply.result.success, false);
  assert.match(r.replies[0].reply.result.contentItems[0].text, /Not sent: no spoken delegation/);
  assert.equal(r.host.dispatched.length, 0);
  assert.equal(r.call.state, "connected", "a refused send does not end the call");
});

test("unexpected server requests are refused and end the call", async (t) => {
  for (const req of [
    { method: "item/commandExecution/requestApproval", params: { command: "ls" } },
    { method: "item/fileChange/requestApproval", params: {} },
    { method: "mcpServer/elicitation/request", params: {} },
    { method: "item/tool/call", params: { tool: "shell", arguments: { cmd: "ls" } } },
  ]) {
    await t.test(`${req.method}${req.params.tool ? ":" + req.params.tool : ""}`, async () => {
      const r = await runTurn({ handoffs: [{ handoffId: "h-1" }], requests: [req, sendRequest] });
      assert.equal(r.replies[0].reply.error.code, -32601);
      assert.equal(r.call.state, "failed");
      assert.equal(r.violations.length, 1);
      assert.equal(r.replies[1].reply.result.success, false, "nothing is sent after the call failed");
      assert.equal(r.host.dispatched.length, 0);
    });
  }
});

test("isolation failures end the call before anything is sent", async (t) => {
  await t.test("extra model-visible tool", async () => {
    const r = await runTurn({
      surface: ["functions.exec", "functions.wait", "functions.shell"],
      handoffs: [{ handoffId: "h-1" }],
      requests: [sendRequest],
    });
    assert.match(r.violations[0], /relay tool surface/);
    assert.equal(r.call.state, "failed");
    assert.equal(r.host.dispatched.length, 0);
  });
  await t.test("relay starts another thread", async () => {
    const r = await runTurn({
      foreignThread: true,
      handoffs: [{ handoffId: "h-1" }],
      requests: [sendRequest],
    });
    assert.match(r.violations[0], /another thread/);
    assert.equal(r.host.dispatched.length, 0);
  });
});

test("ambiguous delegations on one relay turn are refused", async () => {
  const r = await runTurn({
    handoffs: [{ handoffId: "h-1" }, { handoffId: "h-2", mode: "steer" }],
    requests: [sendRequest],
  });
  assert.match(r.replies[0].reply.result.contentItems[0].text, /several spoken delegations/);
  assert.equal(r.host.dispatched.length, 0);
});

test("steps and evidence never carry request text or history", async () => {
  const r = await runTurn({ handoffs: [{ handoffId: "h-1" }], requests: [readRequest, sendRequest] });
  const logged = JSON.stringify({
    steps: r.steps,
    violations: r.violations,
    report: { ...r.report, execOutputs: undefined },
  });
  assert.ok(!logged.includes(REQUEST_TEXT));
  assert.ok(!logged.includes("greeting.txt"));
  assert.ok(!logged.includes("Propose two names"));
});

test("stop disposes of the relay even if the server hangs", async () => {
  process.env.SCRIPTED_PEER = JSON.stringify({ hang: true });
  const conn = new CodexRelayConnection({
    command: [process.execPath, PEER],
    onServerRequest: async () => ({}),
    onNotification: () => {},
  });
  await conn.initialize();
  const t0 = Date.now();
  const stop = await conn.request("thread/realtime/stop", { threadId: "relay-thread-1" }, 300).then(
    () => "ok",
    (e) => e.message,
  );
  await conn.dispose(300);
  assert.match(stop, /timed out/);
  assert.equal(conn.closed, true);
  assert.ok(Date.now() - t0 < 2000);
});
