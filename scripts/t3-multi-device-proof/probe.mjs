import { parseArgs } from "node:util";
import { descriptor, exchange, originOf, pair, request } from "./t3-client.mjs";
import { listen, probeTunnel } from "./tunnel.mjs";

const log = (entry) => console.log(JSON.stringify({ at: new Date().toISOString(), ...entry }));
const MAX_THREAD_ID_BYTES = 4096;
const usage = `bun scripts/t3-multi-device-proof/probe.mjs --manual <listen|dial|chat>
  listen --echo-only              Print a passive loopback port and wait.
  Other modes require --local-origin URL --local-id ID.
  listen                          Print the disposable TCP port and wait.
  dial --peer-id ID --port PORT  Read a local pairing code from stdin.
       [--source-scope "…"] [--idle SECONDS] [--hold SECONDS] [--echo-only]
       [--route URL]  Choose one of the peer addresses returned by local T3.
  chat --peer-id ID --thread ID --webview EXECUTABLE
                                 Read a fresh local pairing code from stdin.`;

function seconds(input) {
  const value = Number(input ?? 0);
  if (!Number.isInteger(value) || value < 0 || value > 1800) {
    throw new Error("Duration must be an integer from 0 to 1800 seconds");
  }
  return value;
}

function probePort(input) {
  const port = Number(input);
  if (!Number.isInteger(port) || port < 1024 || port > 65535 || (port >= 3773 && port <= 3783)) {
    throw new Error("Expected the destination probe listener's disposable TCP port");
  }
  return port;
}

function environmentId(input) {
  if (!/^[a-zA-Z0-9_-]{1,128}$/.test(input ?? "")) throw new Error("Expected an environment ID");
  return input;
}

function threadId(input) {
  if (!input || Buffer.byteLength(input) > MAX_THREAD_ID_BYTES ||
      input !== input.trim() || input === "." || input === ".." || /[/\\?#\p{Cc}]/u.test(input)) {
    throw new Error("Expected a thread ID");
  }
  return input;
}

async function startListener(origin, echoOnly) {
  const listener = await listen(origin, log, { echoOnly });
  log({
    listeningOnLoopback: listener.port,
    listenerVerification: echoOnly ? "skipped" : "rpc-ticket",
  });
  process.once("SIGINT", listener.close);
  process.once("SIGTERM", listener.close);
}

async function run() {
  const { positionals: [command], values } = parseArgs({
    allowPositionals: true,
    options: {
      help: { type: "boolean" }, manual: { type: "boolean" },
      "echo-only": { type: "boolean" },
      "local-origin": { type: "string" }, "local-id": { type: "string" },
      "peer-id": { type: "string" }, port: { type: "string" },
      "source-scope": { type: "string" }, idle: { type: "string" }, hold: { type: "string" },
      thread: { type: "string" }, webview: { type: "string" }, route: { type: "string" },
    },
  });
  if (values.help) return console.log(usage);
  if (!values.manual || !["listen", "dial", "chat"].includes(command)) throw new Error(usage);
  const echoOnly = values["echo-only"] === true;
  if (command === "chat" && echoOnly) throw new Error(usage);
  if (command === "listen" && echoOnly) return startListener(undefined, true);
  const origin = originOf(values["local-origin"]);
  const localId = environmentId(values["local-id"]);
  const info = await descriptor(origin, localId);
  log({ localVersion: info.version, protocol: info.protocol });
  if (command === "listen") {
    if (new URL(origin).hostname !== "127.0.0.1") {
      throw new Error("Listener requires a loopback T3 origin");
    }
    return startListener(origin, false);
  }
  const remoteId = environmentId(values["peer-id"]);
  if (remoteId === localId) throw new Error("Source and destination must be different environments");
  const port = command === "dial" ? probePort(values.port) : undefined;
  const route = values.route && originOf(values.route);
  const idle = seconds(values.idle);
  const hold = seconds(values.hold);
  const thread = command === "chat" ? threadId(values.thread) : undefined;
  if (thread && !values.webview) throw new Error("Pass the compiled probe WebView executable");
  const code = (await Bun.stdin.text()).trim();
  if (!code || /\s/.test(code)) throw new Error("Provide one local pairing code via stdin");
  const local = await exchange(origin, code, values["source-scope"]);
  log({ localScopes: local.scopes });
  const { remote, credential } = await pair(origin, local.token, remoteId, log, route);
  if (thread) {
    const url = new URL(`/${remoteId}/${encodeURIComponent(thread)}`, remote);
    if (["localhost", "127.0.0.1", "[::1]"].includes(url.hostname)) {
      throw new Error("Embedded chat proof requires a non-loopback peer address");
    }
    url.hash = `token=${encodeURIComponent(credential)}`;
    const view = Bun.spawn([values.webview], {
      stdin: Buffer.from(url.href + "\n"),
      stdout: "inherit",
      stderr: "inherit",
    });
    if (await view.exited) throw new Error("Embedded chat probe ended with an error");
    return;
  }
  const session = await exchange(remote, credential);
  log({ remoteScopes: session.scopes, redeemedWithoutDpop: true });
  const status = await request(remote, "/api/auth/session", { token: session.token });
  log({ remoteSessionAuthenticated: status.authenticated === true });
  if (status.authenticated !== true) throw new Error("Destination did not confirm the minted session");
  if (idle) {
    const state = await request(remote, "/api/connect/link-state", { token: session.token })
      .catch(() => null);
    const tunnelHostname = state?.tunnelHostname;
    log({
      usesT3Connect: typeof tunnelHostname === "string" && tunnelHostname.length > 0
        ? new URL(remote).hostname.toLowerCase() === tunnelHostname.toLowerCase()
        : null,
    });
  }
  if (echoOnly) log({ listenerVerification: "skipped" });
  await probeTunnel(remote, session.token, port, { idle, hold, log, echoOnly });
}

try { await run(); } catch (error) {
  // Expected errors are constructed locally. Argument parser errors can contain raw input.
  if (error.code?.startsWith("ERR_PARSE_ARGS")) console.error(usage);
  else console.error(error.message);
  process.exitCode = 1;
}
