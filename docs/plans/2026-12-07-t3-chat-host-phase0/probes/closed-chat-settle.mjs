// CDN-3664 pre-upgrade inventory and explicitly reviewed send.
import { execFileSync } from "node:child_process";
import { readFileSync, statSync } from "node:fs";
import { resolve } from "node:path";
import { parseArgs } from "node:util";
import { connectToHost, dispatchClosedChats } from "./closed-chat-settle-dispatch.mjs";

const closedChatQuery = `
  SELECT id AS agentRunId, t3_environment_id AS environmentId,
         t3_thread_id AS threadId, conversation_title AS title, closed_at AS closedAt
  FROM agent_runs
  WHERE host = 't3_thread' AND closed_at IS NOT NULL
    AND length(trim(t3_thread_id)) > 0
  ORDER BY closed_at, id
`;

function readClosedChats(database) {
  const filename = resolve(database);
  if (!statSync(filename).isFile()) throw new Error("Expected a SQLite database file");
  const output = execFileSync("sqlite3", ["-readonly", "-json", filename, closedChatQuery], {
    encoding: "utf8",
  });
  return output.trim() ? JSON.parse(output) : [];
}

function matchesReviewedInventory(reviewed, current) {
  return Array.isArray(reviewed) && reviewed.length === current.length &&
    current.every((row, index) => {
      const approved = reviewed[index];
      const status = row.status === "already_settled" && approved?.status === "settle"
        ? "settle" : row.status;
      return JSON.stringify(approved) === JSON.stringify({ ...row, status });
    });
}

async function inventory(rows, host) {
  const chats = [];
  for (const row of rows) {
    const canRead = host?.environmentId === row.environmentId;
    const snapshot = canRead ? await host.readThread(row.threadId) : { status: "environment_disconnected" };
    chats.push({ ...row, title: row.title ?? snapshot.title ?? null, status: snapshot.status });
  }
  return chats;
}

try {
  const { values } = parseArgs({
    options: { database: { type: "string" }, send: { type: "string" } },
  });
  if (!values.database?.trim()) {
    throw new Error("Usage: node closed-chat-settle.mjs --database <snapshot.db> [--send <reviewed-inventory.json>]");
  }
  const rows = readClosedChats(values.database);
  const host = await connectToHost({ sending: Boolean(values.send) });
  const chats = await inventory(rows, host);
  if (values.send) {
    const approved = JSON.parse(readFileSync(values.send, "utf8"));
    if (!matchesReviewedInventory(approved.chats, chats)) {
      throw new Error("Inventory differs from the reviewed file. Generate and review a new inventory.");
    }
    const outcomes = await dispatchClosedChats(chats, host);
    console.log(JSON.stringify({ outcomes }, null, 2));
    if (outcomes.some(({ status }) => status !== "settled")) process.exitCode = 2;
  } else {
    const counts = {};
    for (const { status } of chats) counts[status] = (counts[status] ?? 0) + 1;
    console.log(JSON.stringify({ counts, chats }, null, 2));
  }
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
