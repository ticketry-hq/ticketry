import assert from "node:assert/strict";
import test from "node:test";
import { VoiceCall } from "../callCoordinator.mjs";
import { negotiate } from "../negotiation.mjs";

function setup() {
  const call = new VoiceCall({});
  call.relayThreadId = "relay";
  const requests = new Map();
  const answers = [];
  const ack = Promise.withResolvers();
  const waitFor = (name, ms, matches) =>
    new Promise((resolve) => {
      requests.set(name, (params) => {
        if (matches(params)) resolve(params);
      });
    });
  const emit = (event, data = {}) => requests.get("thread/realtime/" + event)({ threadId: "relay", ...data });
  const conn = {
    request(method, params) {
      assert.equal(method, "thread/realtime/start");
      assert.equal(params.clientManagedHandoffs, true);
      assert.equal(params.flushTranscriptTailOnSessionEnd, false);
      assert.equal(params.includeStartupContext, false);
      assert.equal(params.voiceSessionId, call.binding.callId);
      return ack.promise;
    },
  };
  const peer = {
    offer: "offer",
    answer: async (sdp) => answers.push(sdp),
    stats: async () => ({
      connection: "connected",
      dcOpen: true,
      inboundTrack: true,
      inbound: { packets: 2 },
    }),
  };
  const result = negotiate({ call, conn, peer, waitFor, initialItems: [] });
  return { emit, call, ack, answers, peer, result };
}

test("session and SDP may precede the start reply in either order", async () => {
  for (const order of [
    ["started", "sdp"],
    ["sdp", "started"],
  ]) {
    const r = setup();
    r.emit("sdp", { threadId: "foreign", sdp: "wrong" });
    for (const name of order) r.emit(name, { sdp: "answer", version: "v3" });
    await new Promise((resolve) => setImmediate(resolve));
    assert.equal(r.call.state, "starting");
    assert.deepEqual(r.answers, ["answer"]);
    r.ack.resolve({});
    assert.equal((await r.result).usable, true);
    assert.equal(r.call.state, "connected");
  }
});

test("an error or closure wins even if the start RPC hangs", async () => {
  for (const name of ["error", "closed"]) {
    const r = setup();
    r.emit(name);
    await assert.rejects(r.result, /ended during negotiation/);
    assert.notEqual(r.call.state, "connected");
  }
});

test("late SDP cannot restart an ended call", async () => {
  const r = setup();
  r.ack.resolve({});
  r.call.revoke("stop");
  r.emit("sdp", { sdp: "late" });
  await assert.rejects(r.result, /ended/);
  assert.deepEqual(r.answers, []);
});

test("a control channel without audio packets never counts as connected", async () => {
  const r = setup();
  r.peer.stats = async () => {
    r.emit("closed");
    return { connection: "connected", dcOpen: true, inboundTrack: true, inbound: { packets: 0 } };
  };
  r.ack.resolve({});
  r.emit("sdp", { sdp: "answer" });
  r.emit("started", { version: "v3" });
  await assert.rejects(r.result, /ended/);
  assert.notEqual(r.call.state, "connected");
});
