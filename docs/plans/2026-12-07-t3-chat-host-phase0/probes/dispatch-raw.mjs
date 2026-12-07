import { connect } from "./t3rpc.mjs";
const c = await connect();
for (const arg of process.argv.slice(2)) { const r = await c.call("orchestration.dispatchCommand", JSON.parse(arg)); console.log(r._tag, JSON.stringify(r.value ?? r.cause).slice(0, 300)); }
c.close();
