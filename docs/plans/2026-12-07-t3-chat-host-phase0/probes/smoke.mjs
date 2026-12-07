import { connect } from "./t3rpc.mjs";
const c = await connect();
const r = await c.call("orchestration.getThreadProjection", { threadId: "does-not-exist" });
console.log(JSON.stringify(r).slice(0, 600));
c.close();
