// One live call bound to one T3 destination. The destination is fixed at
// start from trusted host state; the relay and page can never choose it.
import crypto from "node:crypto";
import { attributedConversation } from "./conversation.mjs";

const TERMINAL_RUN = new Set([
  "completed",
  "failed",
  "cancelled",
  "canceled",
  "interrupted",
  "stopped",
  "errored",
  "settled",
]);

export class StaleCallError extends Error {}

export class VoiceCall {
  constructor({
    t3,
    selection,
    runId,
    endpoint,
    environmentId,
    threadId,
    viewLabel,
    generation,
    handoffWaitMs = 20000,
    dispatchTimeoutMs = 15000,
  }) {
    this.t3 = t3;
    this.selection = selection;
    this.binding = Object.freeze({
      callId: crypto.randomUUID(),
      runId,
      endpoint,
      environmentId,
      threadId,
      viewLabel,
      generation,
    });
    this.state = "starting"; // starting -> connected -> stopping -> ended | failed
    this.relayThreadId = null;
    this.handoffs = new Map(); // relay turnId -> [{ handoffId, sourceEventIds, inputItemId }]
    this.receipts = new Map(); // handoffId -> receipt
    this.sendChain = Promise.resolve();
    this.sent = [];
    this.refused = [];
    this.handoffWaitMs = handoffWaitMs;
    this.dispatchTimeoutMs = dispatchTimeoutMs;
  }

  revoke(reason) {
    if (this.state === "ended" || this.state === "failed") return;
    this.state = reason === "stop" || reason.startsWith("realtime closed") ? "ended" : "failed";
    this.revokedReason = reason;
  }

  get live() {
    return this.state === "starting" || this.state === "connected";
  }

  async ensureSelected() {
    if (this.selection) {
      const selected = await this.selection().catch(() => null);
      if (
        !selected ||
        ["runId", "threadId", "environmentId", "endpoint", "viewLabel", "generation"].some(
          (key) => selected[key] !== this.binding[key],
        )
      ) {
        this.revoke("selection changed");
        throw new StaleCallError("selection changed");
      }
    }
    if (!this.live) throw new StaleCallError("call ended during revalidation");
  }

  // Revalidate before every privileged read or write.
  async revalidate(expect) {
    if (!this.live) throw new StaleCallError(`call ${this.state}`);
    if (expect && (expect.callId !== this.binding.callId || expect.generation !== this.binding.generation))
      throw new StaleCallError("stale call identity");
    await this.ensureSelected();
    const env = await this.t3.http("GET", "/.well-known/t3/environment");
    if (env.body?.environmentId !== this.binding.environmentId)
      throw new StaleCallError("environment changed");
    await this.ensureSelected();
    const snap = await this.t3.http("GET", `/api/orchestration/threads/${this.binding.threadId}/bounded`);
    if (snap.status !== 200 || snap.body?.projection?.thread?.id !== this.binding.threadId)
      throw new StaleCallError("bound thread unavailable");
    if (snap.body.projection.thread.deletedAt || snap.body.projection.thread.archivedAt)
      throw new StaleCallError("bound thread closed");
    if (!this.live) throw new StaleCallError("call ended during revalidation");
    await this.ensureSelected();
    return snap.body;
  }

  async readConversation() {
    const snap = await this.revalidate();
    if (snap.hasMoreHistory || !Array.isArray(snap.projection.visibleTurnItems))
      throw new Error("incomplete short conversation");
    return {
      snapshotSequence: snap.snapshotSequence,
      entries: attributedConversation(this.binding.threadId, snap.projection),
    };
  }

  // Committed delegations or host-bound turn/start results, keyed by tool turn.
  // Several handoffs steering one turn make that turn ambiguous: no send binds to it.
  recordHandoff(item) {
    const list = this.handoffs.get(item.turnId) ?? [];
    if (!list.some((h) => h.handoffId === item.handoffId))
      list.push({
        handoffId: item.handoffId,
        sourceEventIds: item.sourceEventIds,
        inputItemId: item.inputItemId,
      });
    this.handoffs.set(item.turnId, list);
  }

  async #handoffFor(relayTurnId, waitMs) {
    const end = Date.now() + waitMs;
    while (!this.handoffs.get(relayTurnId)?.length && Date.now() < end && this.live)
      await new Promise((r) => setTimeout(r, 100));
    return this.handoffs.get(relayTurnId) ?? [];
  }

  // Serialized per call. One receipt per spoken delegation.
  sendUserRequest({ relayThreadId, relayTurnId, text }) {
    const run = async () => {
      if (relayThreadId !== (this.toolThreadId ?? this.relayThreadId))
        return this.#refuse("relay thread is not this call's relay");
      const bound = await this.#handoffFor(relayTurnId, this.handoffWaitMs);
      if (!this.live) return this.#refuse("call ended");
      if (bound.length === 0) return this.#refuse("no spoken delegation is bound to this relay turn");
      if (bound.length > 1) return this.#refuse("several spoken delegations steer this relay turn");
      const handoff = bound[0];
      const prior = this.receipts.get(handoff.handoffId);
      if (prior) return { ...prior, duplicate: true };
      if (typeof text !== "string" || !text.trim() || text.length > 4000)
        return this.#refuse("request text is empty or too long");
      const commandId = crypto.randomUUID();
      const messageId = crypto.randomUUID();
      let snap;
      try {
        snap = await this.revalidate();
      } catch (e) {
        return this.#refuse(e instanceof StaleCallError ? e.message : "chat unavailable");
      }
      let ws;
      try {
        ws = await this.t3.connect();
        snap = await this.revalidate();
      } catch {
        ws?.close();
        return this.#refuse("chat unavailable before dispatch");
      }
      if (this.state !== "connected" || bound.length !== 1) {
        ws.close();
        return this.#refuse("call or handoff changed");
      }
      const p = snap.projection;
      const active = p.runs.find((r) => !TERMINAL_RUN.has(r.status));
      const caps = p.providerSessions?.[0]?.capabilities?.turns ?? {};
      let dispatchMode;
      if (!active) dispatchMode = { type: "start_immediately" };
      else if (caps.supportsQueuedMessages) dispatchMode = { type: "queue_after_active" };
      else {
        ws.close();
        return this.#refuse("the agent is busy and this chat cannot queue; try again when it is idle");
      }
      const before = {
        modelSelection: JSON.stringify(p.thread.modelSelection),
        provider: p.thread.providerInstanceId,
        runtimeMode: p.thread.runtimeMode,
        worktreePath: p.thread.worktreePath,
      };
      let exit, timer;
      try {
        exit = await Promise.race([
          ws.call("orchestration.dispatchCommand", {
            type: "message.dispatch",
            commandId,
            threadId: this.binding.threadId,
            messageId,
            text: text.trim(),
            attachments: [],
            createdBy: "user",
            creationSource: "web",
            dispatchMode,
          }),
          new Promise((r) => {
            timer = setTimeout(() => r({ _tag: "Timeout" }), this.dispatchTimeoutMs);
          }),
        ]);
      } catch {
        exit = { _tag: "Unknown" };
      } finally {
        clearTimeout(timer);
        ws.close();
      }
      let status;
      if (exit._tag === "Success") status = dispatchMode.type === "queue_after_active" ? "queued" : "sent";
      else if (exit._tag === "Failure") status = "refused";
      else {
        const check = await this.revalidate().catch(() => null);
        status = (check?.projection?.messages ?? []).some((m) => m.id === messageId) ? "sent" : "unconfirmed";
      }
      const receipt = {
        status,
        messageId,
        commandId,
        dispatchMode: dispatchMode.type,
        handoffId: handoff.handoffId,
        before,
      };
      this.receipts.set(handoff.handoffId, receipt);
      this.sent.push(receipt);
      return receipt;
    };
    const next = this.sendChain.then(run, run);
    this.sendChain = next.catch(() => {});
    return next;
  }

  #refuse(reason) {
    this.refused.push(reason);
    return { status: "refused", reason };
  }
}
