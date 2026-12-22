import test from "node:test";
import assert from "node:assert/strict";
import { VoiceCall } from "../callCoordinator.mjs";
import { fakeT3Host } from "./fakeT3Host.mjs";

function fixture() {
  const t3 = fakeT3Host();
  const selected = {
    endpoint: "fake://t3",
    generation: 4,
    viewLabel: "chat-1",
    threadId: t3.threadId,
    runId: "fixture",
    environmentId: "env-1",
  };
  const call = new VoiceCall({ t3, ...selected, selection: async () => selected });
  call.state = "connected";
  call.relayThreadId = "relay";
  call.recordHandoff({ turnId: "turn", handoffId: "handoff", inputItemId: "item", sourceEventIds: ["item"] });
  const send = () =>
    call.sendUserRequest({ relayThreadId: "relay", relayTurnId: "turn", text: "Please use option B" });
  return { call, t3, selected, send };
}

test("every native binding field participates in authorization", async () => {
  for (const key of Object.keys(fixture().selected)) {
    const { selected, call, t3, send } = fixture();
    selected[key] = "replaced";
    await assert.rejects(call.readConversation(), /selection changed/);
    assert.equal((await send()).status, "refused");
    assert.equal(t3.dispatched.length, 0);
  }
});

test("navigation away and back during connection cannot reuse the old delegation", async () => {
  const { t3, selected, send } = fixture();
  const connect = t3.connect;
  let closed = false;
  t3.connect = async () => {
    selected.generation++;
    return {
      ...(await connect()),
      close: () => {
        closed = true;
      },
    };
  };
  assert.equal((await send()).status, "refused");
  assert.equal(closed, true);
  assert.equal(t3.dispatched.length, 0);
});

test("lost socket followed by lost history never retries the original write", async () => {
  const { t3, send } = fixture();
  let attempts = 0;
  t3.connect = async () => ({
    close() {},
    async call() {
      attempts++;
      t3.http = async () => {
        throw new Error("offline");
      };
      throw new Error("connection lost");
    },
  });
  const first = await send();
  assert.equal(first.status, "unconfirmed");
  assert.equal((await send()).messageId, first.messageId);
  assert.equal(attempts, 1);
});
