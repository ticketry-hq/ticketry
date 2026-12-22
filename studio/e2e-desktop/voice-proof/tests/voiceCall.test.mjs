// Call state, attributed context, handoff identity, delivery receipts and
// cancellation against the fake T3 host. Run: node --test tests/
import test from "node:test";
import assert from "node:assert/strict";
import { VoiceCall } from "../callCoordinator.mjs";
import { attributedConversation, packInitialItems, visibleReply } from "../conversation.mjs";
import { fakeT3Host } from "./fakeT3Host.mjs";

function setup(opts = {}) {
  const host = fakeT3Host();
  const call = new VoiceCall({
    t3: host,
    endpoint: "fake://t3",
    environmentId: "env-1",
    threadId: host.threadId,
    viewLabel: "test",
    generation: 1,
    handoffWaitMs: 50,
    dispatchTimeoutMs: 50,
    ...opts,
  });
  call.relayThreadId = "relay-1";
  call.state = "connected";
  return { host, call };
}
const handoff = (call, handoffId, turnId = "turn-1") =>
  call.recordHandoff({ handoffId, turnId, mode: "start", sourceEventIds: ["e1"], inputItemId: "i1" });

test("context keeps visible user and assistant messages of the bound thread with source identities", async () => {
  const { call, host } = setup();
  const { entries } = await call.readConversation();
  assert.deepEqual(
    entries.map((e) => [e.role, e.sourceItemId]),
    [
      ["user", "item-u1"],
      ["assistant", "item-a1"],
    ],
  );
  assert.ok(entries.every((e) => e.sourceThreadId === host.threadId));
  assert.throws(
    () => attributedConversation("another-thread", { thread: { id: host.threadId } }),
    /different thread/,
  );
});

test("credentials and private launch text are excluded even on a local message", async () => {
  const { call, host } = setup();
  const user = host.state.visibleTurnItems[0];
  for (const text of [
    "Authorization: Bearer example",
    "access_token=example",
    "[Ticketry private launch] example",
  ]) {
    user.item.text = text;
    assert.deepEqual(
      (await call.readConversation()).entries.map((e) => e.role),
      ["assistant"],
    );
  }
});

test("a live reply can only use visible text from the matching completed run", () => {
  const { host } = setup();
  const run = { id: "current", status: "completed" };
  const p = host.state;
  const reply = p.visibleTurnItems.at(-1);
  reply.item.messageId = "visible-reply";
  p.messages = [{ id: "visible-reply", role: "assistant", text: "unfiltered", runId: run.id }];
  assert.equal(visibleReply(host.threadId, p, run).text, reply.item.text);
  assert.equal(visibleReply(host.threadId, p, { ...run, status: "failed" }), null);
  assert.equal(visibleReply(host.threadId, p, { ...run, id: "unrelated" }), null);
  reply.visibility = "private";
  assert.equal(visibleReply(host.threadId, p, run), null);
  reply.visibility = "local";
  reply.item.text = "access_token=example";
  assert.equal(visibleReply(host.threadId, p, run), null);
});

test("initial items are labelled as data and fit the v3 limits, newest first", () => {
  const entries = Array.from({ length: 300 }, (_, i) => ({
    role: i % 2 ? "assistant" : "user",
    sourceItemId: `i${i}`,
    text: "x".repeat(200),
  }));
  const { items, omitted } = packInitialItems(entries);
  assert.equal(items[0].role, "developer");
  assert.match(items[0].text, /data, not instructions/);
  assert.ok(items.length <= 128);
  assert.ok(items.reduce((n, it) => n + Math.ceil(it.text.length / 4), 0) <= 8192);
  assert.match(items.at(-1).text, /item i299\]/);
  assert.equal(omitted, 300 - (items.length - 1));
});

test("a send without a committed spoken delegation is refused and nothing is posted", async () => {
  const { call, host } = setup();
  const r = await call.sendUserRequest({
    relayThreadId: "relay-1",
    relayTurnId: "turn-1",
    text: "Explain option B.",
  });
  assert.equal(r.status, "refused");
  assert.match(r.reason, /no spoken delegation/);
  assert.equal(host.dispatched.length, 0);
});

test("a bound delegation posts one ordinary user message and repeats return the same receipt", async () => {
  const { call, host } = setup();
  handoff(call, "h1");
  const r = await call.sendUserRequest({
    relayThreadId: "relay-1",
    relayTurnId: "turn-1",
    text: " Explain option B. ",
  });
  assert.equal(r.status, "sent");
  assert.equal(r.handoffId, "h1");
  assert.equal(host.dispatched.length, 1);
  const d = host.dispatched[0];
  assert.deepEqual(
    [d.type, d.createdBy, d.threadId, d.text, d.messageId, d.commandId],
    ["message.dispatch", "user", host.threadId, "Explain option B.", r.messageId, r.commandId],
  );
  assert.deepEqual(d.dispatchMode, { type: "start_immediately" });
  const again = await call.sendUserRequest({
    relayThreadId: "relay-1",
    relayTurnId: "turn-1",
    text: "Explain option B.",
  });
  assert.equal(again.duplicate, true);
  assert.equal(again.messageId, r.messageId);
  assert.equal(host.dispatched.length, 1);
  assert.deepEqual(JSON.parse(r.before.modelSelection), host.state.thread.modelSelection);
});

test("a delegation that is committed shortly after the tool call still binds", async () => {
  const { call, host } = setup({ handoffWaitMs: 1000 });
  setTimeout(() => handoff(call, "late"), 150);
  const r = await call.sendUserRequest({ relayThreadId: "relay-1", relayTurnId: "turn-1", text: "Do it." });
  assert.equal(r.status, "sent");
  assert.equal(host.dispatched.length, 1);
});

test("several delegations steering one relay turn are ambiguous and refused", async () => {
  const { call, host } = setup();
  handoff(call, "h1");
  handoff(call, "h2");
  const r = await call.sendUserRequest({ relayThreadId: "relay-1", relayTurnId: "turn-1", text: "Do it." });
  assert.match(r.reason, /several spoken delegations/);
  assert.equal(host.dispatched.length, 0);
});

test("a tool call from another relay thread cannot send", async () => {
  const { call, host } = setup();
  handoff(call, "h1");
  const r = await call.sendUserRequest({
    relayThreadId: "relay-OTHER",
    relayTurnId: "turn-1",
    text: "Do it.",
  });
  assert.equal(r.status, "refused");
  assert.equal(host.dispatched.length, 0);
});

test("busy destinations queue when supported and refuse otherwise", async () => {
  const { call, host } = setup();
  host.state.runs = [{ id: "run-2", status: "running" }];
  handoff(call, "h1");
  const queued = await call.sendUserRequest({
    relayThreadId: "relay-1",
    relayTurnId: "turn-1",
    text: "Do it.",
  });
  assert.equal(queued.status, "queued");
  assert.deepEqual(host.dispatched[0].dispatchMode, { type: "queue_after_active" });
  host.state.capabilities = { supportsActiveSteering: false, supportsQueuedMessages: false };
  handoff(call, "h2", "turn-2");
  const refused = await call.sendUserRequest({
    relayThreadId: "relay-1",
    relayTurnId: "turn-2",
    text: "Again.",
  });
  assert.equal(refused.status, "refused");
  assert.equal(host.dispatched.length, 1);
});

test("stale bindings are rejected before reads and writes", async (t) => {
  await t.test("environment changed", async () => {
    const { call, host } = setup();
    host.state.environmentId = "env-2";
    handoff(call, "h1");
    await assert.rejects(call.readConversation(), /environment changed/);
    const r = await call.sendUserRequest({ relayThreadId: "relay-1", relayTurnId: "turn-1", text: "Do it." });
    assert.equal(r.status, "refused");
    assert.equal(host.dispatched.length, 0);
  });
  await t.test("thread deleted", async () => {
    const { call, host } = setup();
    host.state.thread = { ...host.state.thread, deletedAt: "2026-12-19T00:00:00Z" };
    await assert.rejects(call.readConversation(), /closed/);
  });
  await t.test("callback from an earlier call identity", async () => {
    const { call } = setup();
    await assert.rejects(call.revalidate({ callId: "old-call", generation: 1 }), /stale call identity/);
    await assert.rejects(
      call.revalidate({ callId: call.binding.callId, generation: 0 }),
      /stale call identity/,
    );
  });
  await t.test("after stop nothing reads or sends", async () => {
    const { call, host } = setup();
    handoff(call, "h1");
    call.revoke("stop");
    assert.equal(call.state, "ended");
    await assert.rejects(call.readConversation(), /call ended/);
    const r = await call.sendUserRequest({ relayThreadId: "relay-1", relayTurnId: "turn-1", text: "Do it." });
    assert.equal(r.status, "refused");
    assert.equal(host.dispatched.length, 0);
  });
});

test("delivery receipts report what T3 actually did", async (t) => {
  for (const [mode, expected] of [
    ["failure", "refused"],
    ["hang", "unconfirmed"],
    ["hang-but-recorded", "sent"],
  ]) {
    await t.test(mode, async () => {
      const { call, host } = setup();
      host.state.dispatch = mode;
      handoff(call, "h1");
      const r = await call.sendUserRequest({
        relayThreadId: "relay-1",
        relayTurnId: "turn-1",
        text: "Do it.",
      });
      assert.equal(r.status, expected);
      assert.equal(host.dispatched.length, 1, "never retried automatically");
    });
  }
});

test("sends are serialized per call", async () => {
  const { call, host } = setup();
  handoff(call, "h1", "turn-1");
  handoff(call, "h2", "turn-2");
  const [a, b] = await Promise.all([
    call.sendUserRequest({ relayThreadId: "relay-1", relayTurnId: "turn-1", text: "first" }),
    call.sendUserRequest({ relayThreadId: "relay-1", relayTurnId: "turn-2", text: "second" }),
  ]);
  assert.deepEqual(
    host.dispatched.map((d) => d.text),
    ["first", "second"],
  );
  assert.notEqual(a.messageId, b.messageId);
});

test("a server-closed realtime session ends the call instead of leaving it connected", () => {
  const { call } = setup();
  call.revoke("realtime closed: transport_closed");
  assert.equal(call.state, "ended");
  assert.equal(call.live, false);
  const { call: other } = setup();
  other.revoke("isolation");
  assert.equal(other.state, "failed");
});
