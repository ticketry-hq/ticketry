import { connect } from "./t3rpc.mjs";
const c = await connect();
const r = await c.call("server.updateSettings", { patch: JSON.parse(process.argv[2]) });
console.log(r._tag, r._tag === "Success" ? JSON.stringify({ mcpServers: r.value.mcpServers, projectSettingsOverrides: r.value.projectSettingsOverrides }).slice(0, 1500) : JSON.stringify(r.cause).slice(0, 800));
c.close();
