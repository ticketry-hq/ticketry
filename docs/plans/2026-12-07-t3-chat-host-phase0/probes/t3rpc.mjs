// Throwaway Phase 0 client for the T3 sidecar's control surface.
// Records every wire frame (token redacted) to $FRAMES_LOG.
import fs from "node:fs";

const S = new URL("..", import.meta.url).pathname;
const BASE = process.env.T3_BASE ?? "http://127.0.0.1:47313";
const TOKEN = JSON.parse(fs.readFileSync(process.env.T3_SESSION_FILE ?? S + "secret/session.json", "utf8")).token;
const FRAMES_LOG = process.env.FRAMES_LOG ?? S + "frames.ndjson";

// Bearer token, WS tickets in ticket-endpoint replies, and wsTicket= in URLs.
const redact = (s) =>
  s
    .split(TOKEN)
    .join("<bearer>")
    .replace(/"ticket":"[^"<][^"]*"/g, '"ticket":"<ws-ticket>"')
    .replace(/(wsTicket=)[^"&\s<]+/g, "$1<ws-ticket>");
export const log = (dir, obj) =>
  fs.appendFileSync(
    FRAMES_LOG,
    redact(JSON.stringify({ at: new Date().toISOString(), dir, ...obj })) + "\n",
  );

export async function http(method, path, body, { record = true, ...options } = {}) {
  const headers = {
    authorization: `Bearer ${TOKEN}`,
    "x-t3-orchestration-protocol": "2",
  };
  if (body !== undefined) headers["content-type"] = "application/json";
  if (record) log("http>", { method, path, body });
  const res = await fetch(BASE + path, {
    ...options,
    method,
    headers,
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const text = await res.text();
  let json;
  try {
    json = JSON.parse(text);
  } catch {
    json = text;
  }
  if (record) log("http<", { status: res.status, path, body: json });
  return { status: res.status, body: json };
}

export async function connect({ requestTimeoutMs, redirect } = {}) {
  const t = await http("POST", "/api/auth/websocket-ticket", undefined, {
    redirect,
    signal: requestTimeoutMs === undefined ? undefined : AbortSignal.timeout(requestTimeoutMs),
  });
  const ticket = t.body.ticket ?? t.body.token ?? t.body.value;
  if (!ticket) throw new Error("no ticket: " + JSON.stringify(t.body));
  const url = `${BASE.replace("http", "ws")}/ws?orchestrationProtocol=2&wsTicket=${encodeURIComponent(ticket)}`;
  const ws = new WebSocket(url);
  let next = 1;
  const pending = new Map();
  const streams = new Map();
  ws.addEventListener("message", (ev) => {
    const raw = typeof ev.data === "string" ? ev.data : Buffer.from(ev.data).toString();
    let frames;
    try {
      frames = JSON.parse(raw);
    } catch {
      log("ws<", { raw: raw.slice(0, 2000) });
      return;
    }
    for (const f of Array.isArray(frames) ? frames : [frames]) {
      log("ws<", { frame: f });
      if (f._tag === "Exit" && pending.has(f.requestId)) {
        pending.get(f.requestId)(f.exit);
        pending.delete(f.requestId);
      } else if (f._tag === "Chunk" && streams.has(f.requestId)) {
        streams.get(f.requestId)(f.values);
        ws.send(JSON.stringify({ _tag: "Ack", requestId: f.requestId }));
      } else if (f._tag === "Ping") {
        ws.send(JSON.stringify({ _tag: "Pong" }));
      }
    }
  });
  let timer;
  try {
    await new Promise((resolve, reject) => {
      if (requestTimeoutMs !== undefined) {
        timer = setTimeout(() => reject(new Error("WebSocket opening timed out")), requestTimeoutMs);
      }
      ws.addEventListener("open", resolve, { once: true });
      ws.addEventListener("error", (e) => reject(new Error("ws error " + e.message)), { once: true });
    });
  } catch (error) {
    ws.close();
    throw error;
  } finally {
    clearTimeout(timer);
  }
  const send = (frame) => {
    log("ws>", { frame });
    ws.send(JSON.stringify(frame));
  };
  return {
    ws,
    send,
    call(tag, payload, { onChunk } = {}) {
      const id = String(next++);
      if (onChunk) streams.set(id, onChunk);
      const done = new Promise((resolve) => pending.set(id, resolve));
      send({ _tag: "Request", id, tag, payload, headers: [] });
      return done;
    },
    close: () => ws.close(),
  };
}

export const env = {
  projectId: process.env.T3_PROJECT_ID ?? "a39be8fd-2e3b-46d7-b462-258a348407f5",
  repo: S + "repo",
};
