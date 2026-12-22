// In-process fake of the T3 0.1.14 surface the voice call uses, with the same
// shape as `t3Client()`: `http(method, path)` and `connect().call(tag, payload)`.
// Tests mutate `host.state` to simulate host changes, deletion, busy runs and
// dispatch failures, and read `host.dispatched` to see what reached the thread.
import crypto from "node:crypto";

export function fakeT3Host({ threadId = crypto.randomUUID(), environmentId = "env-1" } = {}) {
  const state = {
    environmentId,
    thread: {
      id: threadId,
      deletedAt: null,
      archivedAt: null,
      modelSelection: { instanceId: "claudeAgent", model: "claude-haiku-5-5" },
      providerInstanceId: "claudeAgent",
      runtimeMode: "approval-required",
      worktreePath: null,
    },
    runs: [{ id: "run-1", status: "completed" }],
    capabilities: {
      supportsActiveSteering: false,
      supportsSteeringByInterruptRestart: false,
      supportsQueuedMessages: true,
    },
    visibleTurnItems: [
      {
        position: 0,
        visibility: "local",
        sourceThreadId: threadId,
        sourceItemId: "item-u1",
        item: { type: "user_message", text: "Propose two names." },
      },
      {
        position: 1,
        visibility: "local",
        sourceThreadId: threadId,
        sourceItemId: "item-r1",
        item: { type: "reasoning", text: "hidden reasoning" },
      },
      {
        position: 2,
        visibility: "local",
        sourceThreadId: threadId,
        sourceItemId: "item-c1",
        item: { type: "command_execution", text: "launch material" },
      },
      {
        position: 3,
        visibility: "local",
        sourceThreadId: "other-thread",
        sourceItemId: "item-x1",
        item: { type: "assistant_message", text: "from a child thread" },
      },
      {
        position: 4,
        visibility: "private",
        sourceThreadId: threadId,
        sourceItemId: "item-p1",
        item: { type: "assistant_message", text: "private" },
      },
      {
        position: 5,
        visibility: "local",
        sourceThreadId: threadId,
        sourceItemId: "item-a1",
        item: { type: "assistant_message", text: "Option A: hello.md. Option B: greeting.txt." },
      },
    ],
    messages: [],
    dispatch: "success", // success | failure | hang | hang-but-recorded
  };
  const dispatched = [];
  const projection = () => ({
    thread: state.thread,
    runs: state.runs,
    messages: state.messages,
    visibleTurnItems: state.visibleTurnItems,
    providerSessions: [{ capabilities: { turns: state.capabilities } }],
  });

  async function http(method, path) {
    if (method === "GET" && path === "/.well-known/t3/environment")
      return { status: 200, body: { environmentId: state.environmentId, serverVersion: "fake" } };
    const m = path.match(/^\/api\/orchestration\/threads\/([^/]+)\/bounded$/);
    if (method === "GET" && m)
      return m[1] === state.thread.id
        ? { status: 200, body: { snapshotSequence: 1, projection: projection() } }
        : { status: 404, body: { error: "not found" } };
    return { status: 404, body: {} };
  }

  async function connect() {
    return {
      close() {},
      async call(tag, payload) {
        if (tag !== "orchestration.dispatchCommand") return { _tag: "Failure", cause: "unsupported" };
        dispatched.push(payload);
        const record = () => state.messages.push({ id: payload.messageId, role: "user", text: payload.text });
        if (state.dispatch === "failure") return { _tag: "Failure", cause: "refused" };
        if (state.dispatch === "hang") return new Promise(() => {});
        if (state.dispatch === "hang-but-recorded") {
          record();
          return new Promise(() => {});
        }
        record();
        return { _tag: "Success", value: { sequence: dispatched.length } };
      },
    };
  }

  return { http, connect, state, dispatched, threadId };
}
