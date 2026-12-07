import { http } from "./t3rpc.mjs";
import fs from "node:fs";
for (const id of process.argv.slice(2)) {
  const r = await http("GET", `/api/orchestration/threads/${id}`);
  if (r.status !== 200) { console.log(id.slice(0, 8), "HTTP", r.status, JSON.stringify(r.body).slice(0, 200)); continue; }
  const p = r.body.projection;
  if (process.env.SAVE) fs.writeFileSync(`${process.env.SAVE}-${id.slice(0, 8)}.json`, JSON.stringify(r.body, null, 1));
  const t = p.thread;
  console.log(`${id.slice(0, 8)} seq=${r.body.snapshotSequence} archived=${t.archivedAt ?? "-"} deleted=${t.deletedAt ?? "-"} worktree=${t.worktreePath ?? "-"} branch=${t.branch ?? "-"}`);
  for (const run of p.runs) console.log(`  run#${run.ordinal} ${run.id} status=${run.status} q=${run.queuePosition ?? "-"} msg=${run.userMessageId}`);
  for (const s of p.providerSessions) console.log(`  session ${s.driver} status=${s.status} cwd=${s.cwd} err=${s.lastError ?? "-"}`);
  for (const pt of p.providerThreads) console.log(`  providerThread status=${pt.status}`);
  for (const q of p.runtimeRequests) console.log(`  request ${JSON.stringify(q).slice(0, 400)}`);
  for (const m of p.messages) console.log(`  msg ${m.role} ${m.id} ${JSON.stringify(m.text).slice(0, 80)}`);
}
