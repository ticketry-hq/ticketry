import test from "node:test";
import assert from "node:assert/strict";
import { VoiceCall } from "../callCoordinator.mjs";
import { relayObserver } from "../relayPolicy.mjs";
import { startRelays } from "../relayStartup.mjs";
import { PREFLIGHT_CODE } from "../isolation.mjs";

function setup({ account = "chatgpt", status = "disabled", unexpectedThread, forgedOutput, override } = {}) {
  const call = new VoiceCall({ viewLabel: "preflight" });
  const { observe, report } = relayObserver(call);
  const starts = [];
  const step = () => {};
  let completion;
  const waitFor = () => {
    completion = Promise.withResolvers();
    return completion.promise;
  };
  const conn = {
    async request(method, params) {
      if (method === "account/read") return { account: { type: account } };
      if (method === "thread/start") {
        starts.push(params);
        const id = "thread" + starts.length;
        observe("thread/started", { thread: { id: unexpectedThread ? "other" : id } });
        return {
          thread: { id, ephemeral: true },
          sandbox: { type: "readOnly", networkAccess: false },
          runtimeWorkspaceRoots: [],
          approvalPolicy: "never",
          ...override,
        };
      }
      if (method === "mcpServerStatus/list") {
        return { data: [{ runtimeStatus: status, tools: {}, resources: [], resourceTemplates: [] }] };
      }
      assert.equal(method, "turn/start");
      const turn = { id: "turn" + starts.length, status: "completed" };
      const raw = (item) =>
        observe("rawResponseItem/completed", { threadId: params.threadId, turnId: turn.id, item });
      raw({
        type: "additional_tools",
        tools: [
          {
            type: "namespace",
            name: "functions",
            tools: ["exec", "wait"].map((name) => ({ type: "function", name })),
          },
        ],
      });
      raw({
        type: "custom_tool_call",
        call_id: "exec-1",
        name: "exec",
        input: forgedOutput ? "text('PREFLIGHT')" : PREFLIGHT_CODE,
      });
      const keys = starts.at(-1).dynamicTools.map((tool) => tool.name);
      raw({
        type: "custom_tool_call_output",
        call_id: "exec-1",
        output: [{ text: "PREFLIGHT" + JSON.stringify({ keys }) }],
      });
      completion.resolve({ threadId: params.threadId, turn });
      return { turn };
    },
  };
  return { call, starts, launch: () => startRelays({ conn, call, report, waitFor, step, empty: "/empty" }) };
}

test("both isolated contexts are ephemeral and only the tool thread has capabilities", async () => {
  const r = setup();
  const media = await r.launch();
  assert.equal(media.thread.id, r.call.relayThreadId);
  assert.notEqual(r.call.relayThreadId, r.call.toolThreadId);
  assert.equal(r.starts.length, 2);
  assert.deepEqual(
    r.starts[0].dynamicTools.map((t) => t.name),
    ["read_conversation", "send_user_request"],
  );
  assert.deepEqual(r.starts[1].dynamicTools, []);
  for (const req of r.starts) {
    assert.equal(req.ephemeral, true);
    assert.deepEqual(req.environments, []);
    assert.deepEqual(req.runtimeWorkspaceRoots, []);
    assert.equal(req.approvalPolicy, "never");
    assert.equal(req.sandbox, "read-only");
  }
});

test("an API key account never creates a relay thread", async () => {
  const r = setup({ account: "apiKey" });
  await assert.rejects(r.launch(), /ChatGPT/);
  assert.equal(r.starts.length, 0);
});

test("refuse unexpected threads, active MCP, forged probe output or sandbox drift", async () => {
  for (const options of [
    { status: "connected" },
    { forgedOutput: true },
    { unexpectedThread: true },
    { override: { runtimeWorkspaceRoots: ["/project"] } },
    { override: { approvalPolicy: "on-request" } },
    { override: { sandbox: { type: "readOnly", networkAccess: true } } },
  ]) {
    const r = setup(options);
    await assert.rejects(r.launch(), /sandbox|isolation/);
    assert.equal(r.starts.length, 1);
  }
});
