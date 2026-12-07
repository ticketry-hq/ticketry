#!/usr/bin/env node
// Phase 0B identity probe: a minimal stdio MCP server.
// Reports ONLY identity fields: T3CODE_* variable names (values only for thread/project/run ids),
// whether PROBE_RUN_CREDENTIAL is present (and a short hash, never the value), cwd, ppid and the
// parent's command name. It never records the rest of its environment.
import fs from "node:fs";
import crypto from "node:crypto";
import { execFileSync } from "node:child_process";

const OUT = process.env.PROBE_OUT_DIR ?? new URL("../probe-out/", import.meta.url).pathname;
const LABEL = process.argv[2] ?? "env-wide";
fs.mkdirSync(OUT, { recursive: true });

const ID_VALUE_NAMES = /^T3CODE_(THREAD|PROJECT|RUN|ENVIRONMENT)_ID$/;
function identity() {
  const t3 = {};
  for (const k of Object.keys(process.env).filter((k) => k.startsWith("T3CODE_")).sort()) {
    t3[k] = ID_VALUE_NAMES.test(k) ? process.env[k] : "<present>";
  }
  const cred = process.env.PROBE_RUN_CREDENTIAL;
  let parent = "?";
  try {
    parent = execFileSync("ps", ["-o", "comm=", "-p", String(process.ppid)]).toString().trim();
  } catch {}
  let grand = "?";
  try {
    const gp = execFileSync("ps", ["-o", "ppid=", "-p", String(process.ppid)]).toString().trim();
    grand = execFileSync("ps", ["-o", "comm=", "-p", gp]).toString().trim();
  } catch {}
  return {
    label: LABEL,
    pid: process.pid,
    ppid: process.ppid,
    parentCommand: parent.split("/").pop(),
    grandparentCommand: grand.split("/").pop(),
    cwd: process.cwd(),
    cwdCanonical: fs.realpathSync(process.cwd()),
    t3Variables: t3,
    credentialPresent: cred !== undefined,
    credentialSha8: cred ? crypto.createHash("sha256").update(cred).digest("hex").slice(0, 8) : null,
    startedAt: new Date().toISOString(),
  };
}
const me = identity();
fs.writeFileSync(`${OUT}/${LABEL}-${process.pid}.json`, JSON.stringify(me, null, 1));

let buf = "";
process.stdin.on("data", (d) => {
  buf += d;
  let i;
  while ((i = buf.indexOf("\n")) >= 0) {
    const line = buf.slice(0, i).trim();
    buf = buf.slice(i + 1);
    if (!line) continue;
    let msg;
    try {
      msg = JSON.parse(line);
    } catch {
      continue;
    }
    if (msg.id === undefined) continue; // notifications
    const reply = (result) => process.stdout.write(JSON.stringify({ jsonrpc: "2.0", id: msg.id, result }) + "\n");
    if (msg.method === "initialize") {
      reply({
        protocolVersion: msg.params?.protocolVersion ?? "2024-11-05",
        capabilities: { tools: {} },
        serverInfo: { name: `identity-probe-${LABEL}`, version: "0.0.1" },
      });
    } else if (msg.method === "tools/list") {
      reply({
        tools: [
          {
            name: "whoami",
            description: "Report this MCP server's identity probe record (thread id variable, cwd, parent).",
            inputSchema: { type: "object", properties: {} },
          },
        ],
      });
    } else if (msg.method === "tools/call") {
      const now = { ...identity(), calledAt: new Date().toISOString() };
      fs.writeFileSync(`${OUT}/${LABEL}-${process.pid}-call.json`, JSON.stringify(now, null, 1));
      reply({ content: [{ type: "text", text: JSON.stringify(now) }] });
    } else {
      process.stdout.write(JSON.stringify({ jsonrpc: "2.0", id: msg.id, error: { code: -32601, message: "not found" } }) + "\n");
    }
  }
});
