// dispatch.mjs '<command JSON without commandId>'  -> adds a unique commandId
import { connect } from "./t3rpc.mjs";
const c = await connect();
for (const arg of process.argv.slice(2)) {
  const cmd = { commandId: `cmd-${process.hrtime.bigint()}`, ...JSON.parse(arg) };
  const r = await c.call("orchestration.dispatchCommand", cmd);
  console.log(cmd.type, r._tag, r._tag === "Success" ? JSON.stringify(r.value) : JSON.stringify(r.cause).slice(0, 500));
}
c.close();
