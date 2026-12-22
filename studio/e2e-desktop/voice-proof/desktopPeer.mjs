import fs from "node:fs";
import { randomUUID } from "node:crypto";
import net from "node:net";
import readline from "node:readline";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { dirname, join, resolve } from "node:path";
import { T3_BASE, stateDir } from "./stateDir.mjs";

// Another build in a shared checkout can relink the app while a call is live,
// and macOS then kills the running process. Launch a private copy instead.
export function privateExecutable(source, dir) {
  fs.mkdirSync(dir, { mode: 0o700 });
  for (const name of ["ticketry", "ticketry-hook"]) {
    const from = name === "ticketry" ? source : join(dirname(source), name);
    if (name === "ticketry" || fs.existsSync(from))
      fs.copyFileSync(from, join(dir, name), fs.constants.COPYFILE_FICLONE);
  }
  return join(dir, "ticketry");
}

// Only a scratch development endpoint is accepted. The fixture associates the
// selected run with one thread. The actual binding comes back from Ticketry.
export async function openDesktop(threadId, environmentId) {
  const dir = fs.mkdtempSync(stateDir() + "desktop-");
  const endpoint = dir + "/endpoint.json";
  const report = dir + "/report.json";
  const socket = dir + "/peer.sock";
  const tokenPath = dir + "/session.token";
  const t3 = process.env.VOICE_T3_EXECUTABLE;
  if (!t3?.startsWith("/") || !/^http:\/\/127\.0\.0\.1:\d+$/.test(T3_BASE))
    throw new Error("local T3 fixture required");
  fs.writeFileSync(tokenPath, JSON.parse(fs.readFileSync(stateDir() + "session.json")).token, {
    mode: 0o600,
  });
  fs.writeFileSync(
    endpoint,
    JSON.stringify({
      origin: T3_BASE,
      environmentId,
      threads: { "voice-proof": threadId },
      bearerTokenFile: tokenPath,
      pairingCommand: [t3, "auth", "pairing", "create", "--json", "--base-dir", stateDir() + "t3home"],
    }),
  );
  const server = net.createServer();
  server.listen(socket);
  await once(server, "listening");
  const executable = privateExecutable(
    resolve(process.env.CARGO_TARGET_DIR ?? "studio/src-tauri/target", "debug/ticketry"),
    dir + "/app",
  );
  const child = spawn(executable, [], {
    stdio: "ignore",
    env: {
      ...process.env,
      TICKETRY_T3_EXECUTABLE: "",
      TICKETRY_AGENT_CHAT_DEV: endpoint,
      TICKETRY_DATA_DIR: dir + "/data",
      TICKETRY_PRODUCT_DATA_DIR: dir + "/data",
      TICKETRY_AGENT_CHAT_ACCEPTANCE: report,
      MUXED_DATA_DIR: dir + "/data",
      MUXED_FORCE_SQLITE: "true",
      TICKETRY_VOICE_PROOF_SOCKET: socket,
      T3CODE_HOME: stateDir() + "t3home",
    },
  });
  const exited = once(child, "exit");
  let peer;
  try {
    [peer] = await Promise.race([
      once(server, "connection", { signal: AbortSignal.timeout(60000) }),
      exited.then(() => {
        throw new Error("desktop exited before binding");
      }),
    ]);
  } catch (error) {
    child.kill();
    throw error;
  } finally {
    server.close();
  }
  const lines = readline.createInterface({ input: peer })[Symbol.asyncIterator]();
  let chain = Promise.resolve();
  const request = (op, value) => {
    chain = chain.then(async () => {
      peer.write(JSON.stringify({ op, value }) + "\n");
      const line = await lines.next();
      if (line.done) throw new Error("desktop binding revoked");
      const result = JSON.parse(line.value);
      if (result.error) throw new Error(result.error);
      return result;
    });
    return chain;
  };
  peer.on("error", () => peer.destroy());
  return {
    selection: () => request("selection"),
    onClose: (fn) => peer.once("close", fn),
    async media(beginCapture) {
      const { offer } = await request("offer");
      return {
        offer,
        answer: (sdp) => request("answer", sdp),
        stats: () => request("stats"),
        speak: (path) => {
          const audio = fs.readFileSync(path).toString("base64");
          if (!beginCapture(randomUUID())) throw new Error("capture refused");
          return request("speak", audio);
        },
      };
    },
    async release() {
      const timer = setTimeout(() => {
        peer.destroy();
        child.kill();
      }, 3000);
      try {
        return (await request("stop")).released === true;
      } finally {
        peer.destroy();
        exited.finally(() => clearTimeout(timer));
      }
    },
  };
}
