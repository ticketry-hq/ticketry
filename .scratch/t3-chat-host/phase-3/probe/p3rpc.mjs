// Phase 3 probe client. The bearer is minted through the t3w guard and kept in memory only.
// Nothing here prints or saves a bearer token, pairing token or WebSocket ticket.
import fs from "node:fs";
import { execFileSync } from "node:child_process";

const S = new URL("..", import.meta.url).pathname;
export const HOME = S + "home-p3";
export const BASE = "http://127.0.0.1:47334";
const FRAMES = S + "probes-p3/frames.ndjson";
const GUARD = S + "probes/t3w";

function issue(scopes, label) {
  const args = ["auth", "session", "issue", "--json", "--ttl", "1h", "--label", label];
  for (const s of scopes) args.push("--scope", s);
  args.push("--base-dir", HOME);
  const out = execFileSync(GUARD, args, { cwd: HOME, stdio: ["ignore", "pipe", "ignore"], env: { ...process.env, T3CODE_TELEMETRY_ENABLED: "false" } }).toString();
  const token = JSON.parse(out).token;
  if (!token) throw new Error("no token field");
  return token;
}
export const tokens = {};
export function mint() {
  tokens.op = issue(["orchestration:read", "orchestration:operate"], "p3-probe-op");
  tokens.admin = issue(["settings:write", "providers:manage"], "p3-probe-admin");
}
const redact = (s) => {
  for (const t of Object.values(tokens)) s = s.split(t).join("<bearer>");
  return s.replace(/"ticket":"[^"<][^"]*"/g, '"ticket":"<ws-ticket>"').replace(/(wsTicket=)[^"&\s<]+/g, "$1<ws-ticket>");
};
export const log = (dir, obj) => fs.appendFileSync(FRAMES, redact(JSON.stringify({ at: new Date().toISOString(), dir, ...obj })) + "\n");

export async function http(method, path, body, which = "op") {
  const headers = { authorization: `Bearer ${tokens[which]}`, "x-t3-orchestration-protocol": "2" };
  if (body !== undefined) headers["content-type"] = "application/json";
  log("http>", { method, path, body });
  const res = await fetch(BASE + path, { method, headers, body: body === undefined ? undefined : JSON.stringify(body) });
  const text = await res.text();
  let json; try { json = JSON.parse(text); } catch { json = text.slice(0, 500); }
  log("http<", { status: res.status, path, body: json });
  return { status: res.status, body: json };
}

export async function connect(which = "op") {
  const t = await http("POST", "/api/auth/websocket-ticket", undefined, which);
  const ticket = t.body.ticket;
  if (!ticket) throw new Error("no ticket");
  const ws = new WebSocket(`${BASE.replace("http", "ws")}/ws?orchestrationProtocol=2&wsTicket=${encodeURIComponent(ticket)}`);
  let next = 1; const pending = new Map();
  ws.addEventListener("message", (ev) => {
    const raw = typeof ev.data === "string" ? ev.data : Buffer.from(ev.data).toString();
    let frames; try { frames = JSON.parse(raw); } catch { return; }
    for (const f of Array.isArray(frames) ? frames : [frames]) {
      if (f._tag === "Exit") log("ws<", { frame: f });
      if (f._tag === "Exit" && pending.has(f.requestId)) { pending.get(f.requestId)(f.exit); pending.delete(f.requestId); }
      else if (f._tag === "Chunk") ws.send(JSON.stringify({ _tag: "Ack", requestId: f.requestId }));
      else if (f._tag === "Ping") ws.send(JSON.stringify({ _tag: "Pong" }));
    }
  });
  await new Promise((res, rej) => { ws.addEventListener("open", res, { once: true }); ws.addEventListener("error", () => rej(new Error("ws error")), { once: true }); });
  return {
    call(tag, payload) { const id = String(next++); const done = new Promise((r) => pending.set(id, r)); const frame = { _tag: "Request", id, tag, payload, headers: [] }; log("ws>", { frame }); ws.send(JSON.stringify(frame)); return done; },
    close: () => ws.close(),
  };
}
