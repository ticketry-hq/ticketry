import test from "node:test";
import assert from "node:assert/strict";
import { VoiceCall } from "../callCoordinator.mjs";
import { relayServerRequestHandler, relayObserver } from "../relayPolicy.mjs";
import { hostHandoffs } from "../hostHandoffs.mjs";
import { fakeT3Host } from "./fakeT3Host.mjs";

const item = (id) => ({
  type: "handoff_request",
  handoff_id: id,
  item_id: "item-" + id,
  input_transcript: "Ask the agent to do B",
});
const send = (turnId, threadId = "tools") => ({
  threadId,
  turnId,
  callId: "dynamic",
  tool: "send_user_request",
  arguments: { text: "Please use greeting.txt" },
});

function setup() {
  const t3 = fakeT3Host();
  const call = new VoiceCall({
    t3,
    endpoint: "fake://t3",
    environmentId: "env-1",
    threadId: t3.threadId,
    viewLabel: "test",
    generation: 1,
    dispatchTimeoutMs: 100,
  });
  Object.assign(call, { state: "connected", relayThreadId: "media", toolThreadId: "tools" });
  const starts = [],
    feedback = [],
    steps = [],
    queued = [];
  const conn = {
    request(method, params) {
      if (method === "thread/realtime/appendSpeech" || method === "thread/realtime/appendText")
        return feedback.push({ method, ...params });
      assert.equal(method, "turn/start");
      const pending = Promise.withResolvers();
      starts.push({ params, ...pending });
      queued.shift()?.(starts.at(-1));
      return pending.promise;
    },
  };
  const host = hostHandoffs({ call, conn, step: (name, data) => steps.push({ name, ...data }) });
  host.beginCapture("first");
  const handler = relayServerRequestHandler(call, { handoffs: host });
  const observer = relayObserver(call);
  const notify = (method, params) => {
    observer.observe(method, params);
    host.observe(method, params);
  };
  const event = (value, threadId = "media") => notify("thread/realtime/itemAdded", { threadId, item: value });
  const next = () => new Promise((resolve) => queued.push(resolve));
  const complete = (id) => notify("turn/completed", { threadId: "tools", turn: { id, status: "completed" } });
  const tool = (params) => handler("item/tool/call", params);
  return { call, t3, event, notify, complete, tool, next, starts, feedback, steps, host };
}

test("host binds a real handoff to only the requested tool turn, even with a racing tool call", async () => {
  const r = setup();
  const pending = r.next();
  r.event(item("h1"));
  r.event(item("h1"));
  const start = await pending;
  assert.equal(start.params.threadId, "tools");
  assert.equal(JSON.parse(start.params.input[0].text).currentSpokenHandoff, item("h1").input_transcript);
  r.notify("thread/realtime/item/completed", {
    threadId: "media",
    item: { type: "turnInputAccepted", turnId: "t1", handoffId: "unrelated" },
  });
  const beforeAck = r.tool(send("t1"));
  assert.equal(r.t3.dispatched.length, 0);
  start.resolve({ turn: { id: "t1" } });
  assert.equal((await beforeAck).result.success, true);
  await r.tool(send("t1"));
  r.complete("t1");
  await r.host.settled();
  assert.equal(r.call.sent[0].handoffId, "h1");
  assert.equal(r.t3.dispatched.length, 1);
  assert.equal(r.starts.length, 1);
  assert.equal(r.feedback.length, 1);
  assert.equal(r.feedback[0].method, "thread/realtime/appendText");
  assert.equal(r.feedback[0].threadId, "media");
  assert.equal(r.feedback[0].role, "developer");
  assert.match(r.feedback[0].text, /Ticketry posted your message/);
  assert.doesNotMatch(r.feedback[0].text, /greeting|Ask the agent/);
  assert.doesNotMatch(JSON.stringify(r.steps), /greeting|Ask the agent/);
  assert.equal((await r.tool(send("t1"))).result.success, false);
  assert.equal(r.t3.dispatched.length, 1);
});

test("separate handoffs with identical wording start distinct serialized turns", async () => {
  const r = setup();
  let pending = r.next();
  r.event(item("h1"));
  r.host.beginCapture("second");
  r.event(item("h2"));
  for (const id of ["t1", "t2"]) {
    (await pending).resolve({ turn: { id } });
    await r.tool(send(id));
    if (id === "t1") {
      assert.equal(r.starts.length, 1);
      pending = r.next();
    }
    r.complete(id);
  }
  await r.host.settled();
  assert.deepEqual(
    r.call.sent.map((x) => x.handoffId),
    ["h1", "h2"],
  );
  assert.equal(r.t3.dispatched.length, 2);
});

test("no identity is inferred from order, transcript completion, or another thread", async () => {
  const r = setup();
  r.event(item("h1"), "other");
  r.notify("thread/realtime/transcript/done", { threadId: "media", role: "user", text: "send" });
  r.notify("turn/started", { threadId: "tools", turn: { id: "guess" } });
  assert.equal(r.starts.length, 0);
  assert.equal((await r.tool(send("guess"))).result.success, false);
  assert.equal(r.t3.dispatched.length, 0);
});

test("mismatched tool turn, media turn, or stop while starting cannot send", async () => {
  for (const mode of ["wrong-id", "media", "stop"]) {
    const r = setup();
    const pending = r.next();
    r.event(item("h1"));
    const start = await pending;
    const result = r.tool(send(mode === "wrong-id" ? "wrong" : "t1", mode === "media" ? "media" : "tools"));
    if (mode === "stop") r.call.revoke("stop");
    start.resolve({ turn: { id: "t1" } });
    assert.equal((await result).result.success, false);
    r.complete("t1");
    assert.equal(r.t3.dispatched.length, 0);
    assert.equal(r.feedback.length, 0);
  }
});

test("malformed or conflicting source identities revoke before dispatch", async () => {
  for (const bad of [
    { ...item("h1"), item_id: "" },
    { ...item("h1"), input_transcript: "" },
    { ...item("h1"), item_id: "other" },
  ]) {
    const r = setup();
    r.event(item("h1"));
    r.event(bad);
    await r.host.settled();
    assert.equal(r.call.live, false);
    assert.equal(r.t3.dispatched.length, 0);
  }
});

test("no tool requests are authorized during isolation preflight", async () => {
  const r = setup();
  r.call.state = "starting";
  assert.equal((await r.tool({ ...send("t1"), tool: "read_conversation" })).result.success, false);
  assert.equal(r.call.live, false);
});

test("spoken feedback uses an actual refusal even when the relay improvises a success", async () => {
  const r = setup();
  r.t3.state.dispatch = "failure";
  const pending = r.next();
  r.event(item("h1"));
  (await pending).resolve({ turn: { id: "t1" } });
  assert.equal((await r.tool(send("t1"))).result.success, false);
  r.notify("item/completed", {
    threadId: "tools",
    turnId: "t1",
    item: { type: "agentMessage", text: "Sent!" },
  });
  r.complete("t1");
  await r.host.settled();
  assert.equal(r.feedback.length, 1);
  assert.match(r.feedback[0].text, /not sent/);
});

test("navigation after acceptance blocks late speech and keeps the accepted message", async () => {
  const r = setup();
  const pending = r.next();
  r.event(item("h1"));
  (await pending).resolve({ turn: { id: "t1" } });
  assert.equal((await r.tool(send("t1"))).result.success, true);
  r.call.selection = async () => ({ ...r.call.binding, generation: 2 });
  r.complete("t1");
  await r.host.settled();
  assert.equal(r.t3.dispatched.length, 1);
  assert.equal(r.feedback.length, 0);
  assert.equal(r.call.live, false);
});

test("a second delegation with fresh backend IDs cannot repost the same audio input", async () => {
  const r = setup();
  const start = r.next();
  r.event(item("original"));
  (await start).resolve({ turn: { id: "t1" } });
  await r.tool(send("t1"));
  r.complete("t1");
  await r.host.settled();
  assert.equal(r.host.beginCapture("first"), false);
  r.notify("thread/realtime/transcript/done", { threadId: "media", role: "user", text: "again" });
  r.event(item("another-backend-id"));
  await r.host.settled();
  assert.equal(r.starts.length, 1);
  assert.equal(r.t3.dispatched.length, 1);
  assert.equal(r.feedback.length, 1);
  assert.equal(r.steps.at(-1).name, "handoff.ignored");
});
