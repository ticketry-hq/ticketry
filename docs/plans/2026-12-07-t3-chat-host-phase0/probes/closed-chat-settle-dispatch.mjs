// Read the pinned T3 environment and send the reviewed CDN-3664 inventory.
import { randomUUID } from "node:crypto";
import { readFileSync } from "node:fs";

const pin = JSON.parse(readFileSync(new URL("../../../../config/t3-pin.json", import.meta.url)));
const requestTimeoutMs = 5_000;
const requestOptions = () => ({ redirect: "error", signal: AbortSignal.timeout(requestTimeoutMs) });

function bounded(promise) {
  let timer;
  const timeout = new Promise((_, reject) => {
    timer = setTimeout(() => reject(new Error("T3 request timed out")), requestTimeoutMs);
  });
  return Promise.race([promise, timeout]).finally(() => clearTimeout(timer));
}

async function readEnvironment(origin) {
  const response = await fetch(new URL("/.well-known/t3/environment", origin), requestOptions());
  if (!response.ok) throw new Error(`Environment descriptor returned HTTP ${response.status}`);
  const actual = await response.json();
  if (!actual.environmentId || actual.serverVersion !== pin.version ||
      actual.orchestrationProtocolVersion !== pin.protocol ||
      actual.databaseMigration !== pin.migration) {
    throw new Error("T3 environment descriptor differs from config/t3-pin.json");
  }
  return actual.environmentId;
}

async function readThread(rpc, threadId) {
  try {
    const path = `/api/orchestration/threads/${encodeURIComponent(threadId)}`;
    const reply = await rpc.http("GET", path, undefined, { ...requestOptions(), record: false });
    if (reply.status === 404 && reply.body.reason === "thread_not_found") return { status: "missing" };
    const projection = reply.body?.projection;
    if (reply.status === 200 && projection?.thread?.id === threadId && Array.isArray(projection.runs)) {
      const { title, deletedAt, archivedAt, settledOverride } = projection.thread;
      if (deletedAt != null) return { status: "deleted", title };
      if (archivedAt != null) return { status: "archived", title };
      if (settledOverride === "settled") return { status: "already_settled", title };
      const latestRun = projection.runs.reduce((latest, run) =>
        !latest || run.ordinal > latest.ordinal ? run : latest, undefined);
      return { status: "settle", title, expectedLatestRunId: latestRun?.id };
    }
  } catch {
    // A failed read is not evidence that a thread is missing.
  }
  return { status: "environment_disconnected" };
}

export async function connectToHost({ sending }) {
  if (!process.env.T3_BASE && !sending) return null;
  if (!process.env.T3_BASE || !process.env.T3_SESSION_FILE || !process.env.FRAMES_LOG) {
    throw new Error("Set T3_BASE, T3_SESSION_FILE and FRAMES_LOG to read or send to T3");
  }
  const origin = new URL(process.env.T3_BASE);
  if (origin.protocol !== "http:" || origin.hostname !== "127.0.0.1" ||
      origin.href !== origin.origin + "/") {
    throw new Error("T3_BASE must be an HTTP loopback origin at 127.0.0.1");
  }

  try {
    const environmentId = await readEnvironment(origin);
    const rpc = await import("./t3rpc.mjs");
    return {
      environmentId,
      readThread: (threadId) => readThread(rpc, threadId),
      connect: () => rpc.connect({ requestTimeoutMs, redirect: "error" }),
    };
  } catch (error) {
    if (sending) throw error;
    return null;
  }
}

export async function dispatchClosedChats(chats, host) {
  const candidates = chats.filter(({ status }) => status === "settle");
  if (candidates.length === 0) return [];
  const client = await host.connect();
  const outcomes = [];
  const seen = new Set();
  try {
    for (const { threadId } of candidates) {
      if (seen.has(threadId)) continue;
      seen.add(threadId);
      const before = await host.readThread(threadId);
      if (before.status !== "settle") {
        outcomes.push({ threadId, status: "skipped", detail: before.status });
        continue;
      }
      const commandId = `cdn3664-settle-${randomUUID()}`;
      try {
        const reply = await bounded(client.call("orchestration.dispatchCommand", {
          type: "thread.settle", commandId, threadId, expectedLatestRunId: before.expectedLatestRunId,
        }));
        const after = await host.readThread(threadId);
        if (reply._tag === "Success" && after.status === "already_settled") {
          outcomes.push({ threadId, commandId, status: "settled" });
          continue;
        }
        const error = reply.cause?.find(({ _tag }) => _tag === "Fail")?.error;
        if (error?._tag === "OrchestrationV2DispatchCommandError") {
          outcomes.push({ threadId, commandId, status: "refused", detail: error.detail, observed: after.status });
          continue;
        }
        outcomes.push({ threadId, commandId, status: "unconfirmed", observed: after.status });
        break;
      } catch {
        const after = await host.readThread(threadId);
        outcomes.push({ threadId, commandId, status: "unconfirmed", observed: after.status });
        break;
      }
    }
    return outcomes;
  } finally {
    client.close();
  }
}
