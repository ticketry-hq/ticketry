// Minimal T3 0.1.14 orchestration client for the voice proof. Records nothing.
import fs from "node:fs";

export function t3Client({ base, sessionFile }) {
  const token = JSON.parse(fs.readFileSync(sessionFile, "utf8")).token;
  const headers = { authorization: `Bearer ${token}`, "x-t3-orchestration-protocol": "2" };
  async function http(method, path, body) {
    const res = await fetch(base + path, {
      method,
      redirect: "error",
      signal: AbortSignal.timeout(10000),
      headers:
        path === "/.well-known/t3/environment"
          ? {}
          : body === undefined
            ? headers
            : { ...headers, "content-type": "application/json" },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    const text = await res.text();
    let json;
    try {
      json = JSON.parse(text);
    } catch {
      json = text;
    }
    return { status: res.status, body: json };
  }
  async function connect() {
    const t = await http("POST", "/api/auth/websocket-ticket");
    const ticket = t.body.ticket ?? t.body.token;
    if (!ticket) throw new Error(`websocket ticket refused (${t.status})`);
    const ws = new WebSocket(
      `${base.replace("http", "ws")}/ws?orchestrationProtocol=2&wsTicket=${encodeURIComponent(ticket)}`,
    );
    let next = 1;
    const pending = new Map();
    const streams = new Map();
    ws.addEventListener("message", (ev) => {
      const raw = typeof ev.data === "string" ? ev.data : Buffer.from(ev.data).toString();
      let frames;
      try {
        frames = JSON.parse(raw);
      } catch {
        return;
      }
      for (const f of Array.isArray(frames) ? frames : [frames]) {
        if (f._tag === "Exit" && pending.has(f.requestId)) {
          pending.get(f.requestId)(f.exit);
          pending.delete(f.requestId);
        } else if (f._tag === "Chunk" && streams.has(f.requestId)) {
          streams.get(f.requestId)(f.values);
          ws.send(JSON.stringify({ _tag: "Ack", requestId: f.requestId }));
        } else if (f._tag === "Ping") ws.send(JSON.stringify({ _tag: "Pong" }));
      }
    });
    await new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        ws.close();
        reject(new Error("socket timeout"));
      }, 10000);
      ws.addEventListener(
        "open",
        () => {
          clearTimeout(timer);
          resolve();
        },
        { once: true },
      );
      ws.addEventListener(
        "close",
        () => {
          clearTimeout(timer);
          for (const finish of pending.values()) finish({ _tag: "Unknown" });
          pending.clear();
          reject(new Error("socket closed"));
        },
        { once: true },
      );
      ws.addEventListener("error", () => reject(new Error("t3 websocket error")), { once: true });
    });
    return {
      call(tag, payload, { onChunk } = {}) {
        const id = String(next++);
        if (onChunk) streams.set(id, onChunk);
        const done = new Promise((resolve) => pending.set(id, resolve));
        ws.send(JSON.stringify({ _tag: "Request", id, tag, payload, headers: [] }));
        return done;
      },
      close: () => ws.close(),
    };
  }
  return { http, connect };
}
