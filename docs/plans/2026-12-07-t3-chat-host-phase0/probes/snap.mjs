import { http } from "./t3rpc.mjs";
const id = process.argv[2];
const r = await http("GET", `/api/orchestration/threads/${id}`);
if (r.status !== 200) { console.log(r.status, JSON.stringify(r.body).slice(0, 300)); process.exit(0); }
const b = r.body;
const fs = await import("node:fs");
if (process.env.SAVE) fs.writeFileSync(process.env.SAVE, JSON.stringify(b, null, 1));
const t = b.thread ?? b;
console.log("top keys:", Object.keys(b).join(","));
console.log("thread keys:", Object.keys(t).join(","));
