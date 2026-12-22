// The relay boundary: what a voice relay may ask Ticketry for, and what Ticketry
// watches for on the relay connection. Any violation revokes the call.
//
// Server requests: only the two session-local dynamic tools are answered.
// Everything else (approvals, elicitations, other tools) is refused and ends
// the call. Notifications: the model-visible tool surface must stay exactly
// `exec` + `wait`, the relay must not start other threads, and committed
// realtime delegations (`turnInputAccepted`) are recorded as handoff identities.
import { PREFLIGHT_CODE, RELAY_TOOLS } from "./isolation.mjs";
import { toolNames } from "./toolsurface.mjs";

export const EXPECTED_SURFACE = ["functions.exec", "functions.wait"];
const RELAY_TOOL_NAMES = new Set(RELAY_TOOLS.map((t) => t.name));

const toolReply = (text, success) => ({ result: { contentItems: [{ type: "inputText", text }], success } });

export function receiptText(receipt) {
  if (receipt.status === "sent" || receipt.status === "queued")
    return `T3 accepted the request as message ${receipt.messageId} (${receipt.status}). The agent has not answered yet.`;
  if (receipt.status === "unconfirmed") return "Delivery unconfirmed. Check this chat before sending again.";
  return `Not sent: ${receipt.reason ?? "refused by T3"}`;
}

// Returns the `onServerRequest` handler for a CodexRelayConnection.
export function relayServerRequestHandler(
  call,
  { handoffs, onViolation = () => {}, onStep = () => {} } = {},
) {
  return async (method, p) => {
    if (method !== "item/tool/call" || !RELAY_TOOL_NAMES.has(p?.tool)) {
      onViolation("unexpected server request");
      if (call.live) call.revoke("isolation");
      return { error: { code: -32601, message: "refused by Ticketry voice relay" } };
    }
    if (!call.live) return toolReply("This voice call has ended.", false);
    if (
      call.state !== "connected" ||
      p.threadId !== (call.toolThreadId ?? call.relayThreadId) ||
      (call.toolThreadId && !(await handoffs?.authorize(p)))
    ) {
      onViolation("tool call outside an authorized relay turn");
      call.revoke("isolation");
      return toolReply("Not available.", false);
    }
    if (p.tool === "read_conversation") {
      try {
        const { entries } = await call.readConversation();
        onStep("tool.read_conversation", {
          entries: entries.length,
          roles: entries.map((e) => e.role[0]).join(""),
        });
        return toolReply(
          entries.map((e) => `[T3 ${e.role} message · item ${e.sourceItemId}] ${e.text}`).join("\n\n"),
          true,
        );
      } catch (e) {
        return toolReply("Conversation unavailable. Try again from this chat.", false);
      }
    }
    const receipt = await call.sendUserRequest({
      relayThreadId: p.threadId,
      relayTurnId: p.turnId,
      text: p.arguments?.text,
    });
    handoffs?.recordReceipt(receipt);
    onStep("tool.send_user_request", {
      status: receipt.status,
      duplicate: !!receipt.duplicate,
      mode: receipt.dispatchMode,
      reason: receipt.reason,
      handoff: receipt.handoffId?.slice(0, 8),
      chars: p.arguments?.text?.length,
    });
    return toolReply(receiptText(receipt), receipt.status === "sent" || receipt.status === "queued");
  };
}

// Returns `{ observe(method, params), report }` for the relay connection's notifications.
export function relayObserver(call, { onViolation = () => {}, onStep = () => {} } = {}) {
  const report = {
    surfaces: [],
    execOutputs: [],
    foreignThreads: 0,
    relayTurns: 0,
    rawHandoffs: [],
    closed: null,
  };
  const probes = new Map();
  const expected = [...EXPECTED_SURFACE].sort().join(",");
  const violate = (why) => {
    onViolation(why);
    if (call.live) call.revoke("isolation");
  };
  function observe(m, p) {
    const onRelay = call.relayThreadId && p?.threadId === call.relayThreadId;
    const onTools = call.toolThreadId && p?.threadId === call.toolThreadId;
    if (m === "rawResponseItem/completed" && (onRelay || onTools)) {
      if (p.item?.type === "additional_tools") {
        const s = toolNames(p.item).sort().join(",");
        report.surfaces.push(s);
        if (s !== expected) violate("unexpected relay tool surface");
      }
      if (
        call.state === "starting" &&
        p.item?.type === "custom_tool_call" &&
        p.item.name === "exec" &&
        p.item.input?.trim() === PREFLIGHT_CODE &&
        p.item.call_id
      ) {
        probes.set(p.item.call_id, { threadId: p.threadId, turnId: p.turnId });
      }
      if (call.state === "starting" && p.item?.type === "custom_tool_call_output") {
        const probe = probes.get(p.item.call_id);
        probes.delete(p.item.call_id);
        if (probe && probe.threadId === p.threadId && probe.turnId === p.turnId) {
          report.execOutputs.push({
            ...probe,
            output: (p.item.output ?? []).map((o) => o.text ?? "").join("\n"),
          });
        }
      }
    }
    if (m === "turn/started" && onRelay) report.relayTurns += 1;
    if (
      m === "thread/started" &&
      p?.thread?.id !== call.relayThreadId &&
      p?.thread?.id !== call.toolThreadId
    ) {
      if (report.startingThreads) return void report.startingThreads.push(p?.thread?.id);
      report.foreignThreads += 1;
      violate("relay started another thread");
    }
    // Raw backend item: carries handoff_id but is not bound to a relay turn. Kept only as evidence.
    if (m === "thread/realtime/itemAdded" && onRelay && p.item?.type === "handoff_request")
      report.rawHandoffs.push(p.item.handoff_id);
    if (
      m === "thread/realtime/item/completed" &&
      !call.toolThreadId &&
      onRelay &&
      p.item?.type === "turnInputAccepted"
    ) {
      call.recordHandoff(p.item);
      onStep("handoff.accepted", {
        handoff: p.item.handoffId.slice(0, 8),
        mode: p.item.mode,
        sources: p.item.sourceEventIds.length,
      });
    }
    if (m === "thread/realtime/error" && onRelay) onStep("realtime.error", { chars: p.message?.length });
    if (m === "thread/realtime/closed" && onRelay) {
      report.closed = p.reason;
      onStep("realtime.closed", { reason: p.reason, wasLive: call.live });
      if (call.live) call.revoke(`realtime closed: ${p.reason}`);
    }
  }
  return { observe, report };
}
