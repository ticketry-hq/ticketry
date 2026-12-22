// Short-lived, duplex Codex app-server connection for a voice relay probe.
// Never writes user configuration; only per-process -c overrides.
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import readline from "node:readline";

export function userMcpOverride() {
  const home = process.env.CODEX_HOME || path.join(os.homedir(), ".codex");
  let text;
  try {
    text = fs.readFileSync(path.join(home, "config.toml"), "utf8");
  } catch {
    return null;
  }
  // Names of [mcp_servers.<name>] tables (top-level form only).
  const names = new Set();
  for (const m of text.matchAll(/^\s*\[mcp_servers\.("?)([^\]".]+)\1\]/gm)) names.add(m[2]);
  if (names.size === 0) return null;
  return `mcp_servers={${[...names].map((n) => `"${n}"={enabled=false}`).join(",")}}`;
}

export class CodexRelayConnection {
  // `command` replaces the executable for tests, e.g. [process.execPath, "scriptedCodexPeer.mjs"].
  constructor({ executable = "codex", command, extraArgs = [], onServerRequest, onNotification, log }) {
    const args = ["app-server", "--stdio", "-c", "mcp_servers={}"];
    const override = userMcpOverride();
    if (override) args.push("-c", override);
    args.push(...extraArgs);
    const [bin, ...pre] = command ?? [executable];
    const env = { ...process.env };
    delete env.OPENAI_API_KEY;
    delete env.CODEX_API_KEY;
    this.child = spawn(bin, [...pre, ...args], { stdio: ["pipe", "pipe", "pipe"], env });
    this.next = 1;
    this.pending = new Map();
    this.onServerRequest = onServerRequest;
    this.onNotification = onNotification;
    this.log = log ?? (() => {});
    this.closed = false;
    this.child.stderr.resume();
    this.child.stdin.on("error", () => this.child.kill());
    this.child.on("error", () => {
      this.closed = true;
      for (const p of this.pending.values()) {
        clearTimeout(p.timer);
        p.reject(new Error("app-server unavailable"));
      }
      this.pending.clear();
    });
    this.child.on("exit", (code, signal) => {
      this.closed = true;
      for (const p of this.pending.values()) {
        clearTimeout(p.timer);
        p.reject(new Error(`app-server exited ${code ?? signal}`));
      }
      this.pending.clear();
    });
    readline.createInterface({ input: this.child.stdout }).on("line", (line) => this.#onLine(line));
  }

  #write(obj) {
    if (this.closed) throw new Error("app-server closed");
    this.child.stdin.write(JSON.stringify(obj) + "\n");
  }

  async #onLine(line) {
    let msg;
    try {
      msg = JSON.parse(line);
    } catch {
      this.log("protocol", { kind: "unparseable-line" });
      return;
    }
    if (msg.id !== undefined && msg.method === undefined) {
      const p = this.pending.get(msg.id);
      if (!p) return;
      this.pending.delete(msg.id);
      clearTimeout(p.timer);
      if (msg.error) p.reject(Object.assign(new Error(msg.error.message), { rpc: msg.error }));
      else p.resolve(msg.result);
    } else if (msg.id !== undefined && msg.method) {
      let reply;
      try {
        reply = await this.onServerRequest(msg.method, msg.params, msg.id);
      } catch (e) {
        reply = { error: { code: -32603, message: "relay operation failed" } };
      }
      if (this.closed) return;
      if (reply && reply.error) this.#write({ id: msg.id, error: reply.error });
      else this.#write({ id: msg.id, result: reply?.result ?? reply });
    } else if (msg.method) {
      this.onNotification?.(msg.method, msg.params);
    }
  }

  request(method, params, timeoutMs = 15000) {
    const id = this.next++;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(new Error(`${method} timed out after ${timeoutMs}ms`));
      }, timeoutMs);
      this.pending.set(id, { resolve, reject, timer });
      try {
        this.#write({ id, method, params });
      } catch (e) {
        clearTimeout(timer);
        this.pending.delete(id);
        reject(e);
      }
    });
  }

  notify(method, params) {
    this.#write({ method, params });
  }

  async initialize() {
    const r = await this.request("initialize", {
      clientInfo: { name: "ticketry-voice-relay", title: "Ticketry voice relay", version: "0.0.0-probe" },
      capabilities: { experimentalApi: true },
    });
    this.notify("initialized", {});
    return r;
  }

  // Disposes even if the server hangs: kill after a short grace period.
  async dispose(graceMs = 1500) {
    if (this.closed) return;
    try {
      this.child.stdin.end();
    } catch {}
    const exited = new Promise((resolve) => this.child.once("exit", resolve));
    const graceful = await Promise.race([
      exited.then(() => true),
      new Promise((r) => setTimeout(() => r(false), graceMs)),
    ]);
    if (!graceful) {
      try {
        this.child.kill("SIGKILL");
      } catch {}
      // Wait for the kill to land so callers never see a live relay after dispose.
      await Promise.race([exited, new Promise((r) => setTimeout(r, 1000))]);
    }
  }
}
