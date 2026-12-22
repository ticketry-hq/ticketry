import { packInitialItems } from "./conversation.mjs";

const validId = (value) => typeof value === "string" && value.trim() && value.length <= 256;
const speech = {
  sent: "Ticketry posted your message.",
  queued: "Queued for the agent.",
  unconfirmed: "Delivery unconfirmed. Check this chat before sending again.",
  refused: "The request was not sent. Please check the chat.",
};

// A raw handoff doesn't identify Codex's automatic turn. Instead, start an
// isolated tool turn *from* that handoff. Only its JSON-RPC response can grant
// authority, and only within that turn's lifetime. Queueing keeps a new
// turn/start from adding input to an existing turn.
export function hostHandoffs({ call, conn, step }) {
  const items = new Map(),
    handoffs = new Map(),
    turns = new Set();
  let chain = Promise.resolve(),
    active;

  // One locally captured utterance can carry at most one delegation in
  // this short proof. The server can generate another, differently numbered
  // handoff while reading back a receipt. Only the trusted media source
  // supplies a new capture ID. Neither a transcript nor an RPC can reset it.
  const captures = new Set();
  let availableCapture;
  function beginCapture(id) {
    if (call.state !== "connected" || !validId(id) || captures.has(id)) return false;
    captures.add(id);
    availableCapture = id;
    return true;
  }

  function fail(reason) {
    if (!call.live) return;
    call.revoke("delegation identity");
    step("handoff.failed", { reason });
  }

  async function route({ handoffId, itemId, input, capture }) {
    if (call.state !== "connected") return;
    const { entries } = await call.readConversation();
    const history = packInitialItems(entries);
    if (history.omitted || call.state !== "connected") return fail("incomplete context");
    const waiting = Promise.withResolvers();
    const binding = Promise.withResolvers();
    active = { waiting, binding };
    const timer = setTimeout(() => waiting.resolve(null), 60000);
    timer.unref();
    try {
      const { turn } = await conn.request(
        "turn/start",
        {
          threadId: call.toolThreadId,
          effort: "low",
          environments: [],
          input: [
            { type: "text", text: JSON.stringify({ history: history.items, currentSpokenHandoff: input }) },
          ],
        },
        15000,
      );
      if (call.state !== "connected") return;
      if (!validId(turn?.id) || turns.has(turn.id)) return fail("missing or reused turn");
      turns.add(turn.id);
      active.turnId = turn.id;
      call.recordHandoff({
        handoffId,
        turnId: turn.id,
        sourceEventIds: [itemId, capture],
        inputItemId: itemId,
      });
      step("handoff.bound", { source: "turn/start" });
      binding.resolve(turn.id);
      const done = await waiting.promise;
      if (call.state !== "connected") return;
      if (!done || done.id !== turn.id || done.status !== "completed")
        return fail("unexpected turn completion");
      const response = active.receipt ? speech[active.receipt.status] : active.answer;
      if (!response) return fail("missing spoken response");
      await call.ensureSelected();
      // A delivery result is a host fact. Give it a single speech route and
      // never interpolate user input or the agent's answer into that instruction.
      if (active.receipt) {
        await conn.request(
          "thread/realtime/appendText",
          {
            threadId: call.relayThreadId,
            role: "developer",
            text: `Ticketry reports the delivery result for the last delegation. Say this exact sentence aloud now and wait: "${response}"`,
          },
          10000,
        );
      } else {
        await conn.request(
          "thread/realtime/appendSpeech",
          { threadId: call.relayThreadId, text: response },
          10000,
        );
      }
      step("handoff.feedback", { status: active.receipt?.status ?? "discussion" });
    } finally {
      binding.resolve(null);
      clearTimeout(timer);
      active = null;
    }
  }

  function observe(method, params) {
    if (call.state !== "connected") return;
    if (params?.threadId === call.toolThreadId && active) {
      if (method === "turn/completed") {
        active.completed = true;
        active.waiting.resolve(params.turn);
      }
      if (
        method === "item/completed" &&
        params.item?.type === "agentMessage" &&
        params.item.phase !== "commentary" &&
        params.turnId === active.turnId
      ) {
        active.answer = params.item.text?.trim().slice(0, 1500);
      }
      return;
    }
    if (
      params?.threadId !== call.relayThreadId ||
      method !== "thread/realtime/itemAdded" ||
      params.item?.type !== "handoff_request"
    )
      return;
    const { handoff_id: handoffId, item_id: itemId, input_transcript: input } = params.item;
    if (
      !validId(handoffId) ||
      !validId(itemId) ||
      typeof input !== "string" ||
      !input.trim() ||
      input.length > 16000
    ) {
      step("handoff.shape", {
        handoffId: !!validId(handoffId),
        itemId: !!validId(itemId),
        text: typeof input === "string" && !!input.trim(),
      });
      return fail("invalid delegation");
    }
    if (handoffs.has(handoffId) || items.has(itemId)) {
      if (handoffs.get(handoffId) !== itemId || items.get(itemId) !== handoffId)
        fail("conflicting delegation");
      return;
    }
    handoffs.set(handoffId, itemId);
    items.set(itemId, handoffId);
    if (!availableCapture) {
      step("handoff.ignored", { reason: "no unused audio input" });
      return;
    }
    const capture = availableCapture;
    availableCapture = undefined;
    chain = chain
      .then(() => route({ handoffId, itemId, input, capture }))
      .catch(() => fail("relay operation failed"));
  }

  async function authorize(params) {
    const pending = active;
    if (!pending || pending.completed || params.threadId !== call.toolThreadId || !validId(params.turnId))
      return false;
    return (
      (await pending.binding.promise) === params.turnId &&
      active === pending &&
      !pending.completed &&
      call.state === "connected"
    );
  }

  function recordReceipt(receipt) {
    if (active) active.receipt = receipt;
  }

  return { beginCapture, observe, authorize, recordReceipt, settled: () => chain };
}
