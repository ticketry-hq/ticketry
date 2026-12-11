// Opt-in checks for verified standalone T3 distributions. Run directly with Bun.
import { mkdtemp, mkdir, realpath, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { createServer } from "node:net";
import { descriptorPath, exchange, pair, request } from "./t3-client.mjs";
import { checkMove } from "./scratch-move.mjs";
import { checkBoard } from "./scratch-board.mjs";
import { listen, probeTunnel } from "./tunnel.mjs";

const loopback = "127.0.0.1";
const sourceScope = "access:read access:write orchestration:read orchestration:operate";
const previewScope = "terminal:operate";
const excluded = (port) => port >= 3773 && port <= 3783;
const pin = await Bun.file(new URL("../../config/t3-pin.json", import.meta.url)).json();
// My T3 Code was exercised on this official release as well as the built-in pin.
const attachedRelease = {
  version: "0.1.15", protocol: 2,
  tree: {
    root: "t3-0.1.15-darwin-arm64", executable: "t3",
    executableSha256: "2c72a9ac0c2992f97d46c87f56457a1ca9e2bad3b440315cc31b0c67bb75f046",
  },
};

async function reservePort() {
  const socket = createServer();
  await new Promise((resolve, reject) => {
    socket.once("error", reject).listen(0, loopback, resolve);
  });
  return { socket, port: socket.address().port };
}

function t3(binary, home, args, { stdin = "ignore", stdout = "ignore", timeout } = {}) {
  return Bun.spawn([binary, ...args, "--base-dir", home], {
    cwd: home,
    env: {
      HOME: home, CFFIXED_USER_HOME: home, T3CODE_HOME: home, TMPDIR: home,
      PATH: "/usr/bin:/bin:/usr/sbin:/sbin", SHELL: "/usr/bin/true",
    },
    stdin, stdout, stderr: "ignore", timeout,
  });
}

async function pairingCode(binary, home) {
  const child = t3(binary, home, ["auth", "pairing", "create", "--ttl", "5m", "--json"], {
    stdout: "pipe", timeout: 10000,
  });
  const stdout = await new Response(child.stdout).text();
  if (await child.exited) throw new Error("Scratch pairing code issuance failed");
  const code = JSON.parse(stdout).credential;
  if (typeof code !== "string" || !/^[a-zA-Z0-9._~-]+$/.test(code)) {
    throw new Error("Scratch pairing code missing from CLI response");
  }
  return code;
}

async function ownListener(child, port) {
  for (let attempt = 0; attempt < 80 && child.exitCode === null; attempt++) {
    const check = Bun.spawnSync(["/usr/sbin/lsof", "-nP", "-a", "-p", String(child.pid),
      "-iTCP", "-sTCP:LISTEN", "-Fn"], { stderr: "ignore" });
    if (check.stdout.toString().split("\n").includes(`n${loopback}:${port}`)) return;
    await Bun.sleep(100);
  }
  throw new Error("Scratch child did not own its assigned loopback listener");
}

async function waitForDescriptor(origin) {
  for (let attempt = 0; attempt < 50; attempt++) {
    try {
      return await request(origin, descriptorPath);
    } catch {
      await Bun.sleep(100);
    }
  }
  throw new Error("Scratch descriptor did not become ready");
}

async function linkDirection(binary, source, destination) {
  const code = await pairingCode(binary, destination.home);
  const link = t3(binary, source.home, ["environment", "link", "--from", "-", "--access", "full-access"], {
    stdin: Buffer.from(`${destination.origin} ${code}\n`), stdout: "pipe", timeout: 15000,
  });
  const report = await new Response(link.stdout).text();
  if (await link.exited) {
    const reason = ["code refused", "unreachable", "wrong environment answered", "Nothing to link"]
      .find((label) => report.includes(label));
    throw new Error(`Noninteractive full-access link failed on scratch loopback${reason ? `: ${reason}` : ""}`);
  }

}

async function checkDirection(binary, source, destination) {
  await linkDirection(binary, source, destination);
  for (const [name, localScope, remoteScope, expectSourceTerminal, expectDestinationTerminal] of [
    ["restricted to default", sourceScope, undefined, false, false],
    ["restricted to explicit Preview", sourceScope, previewScope, false, true],
    ["default to explicit Preview", undefined, previewScope, true, true],
  ]) {
    console.log(JSON.stringify({ case: name }));
    try {
      await checkExchange(binary, source, destination, {
        localScope, remoteScope, expectSourceTerminal, expectDestinationTerminal,
      });
    } catch (error) {
      console.error(error instanceof SyntaxError ? "Invalid scratch CLI response" : error.message);
      console.log(JSON.stringify({ echoPassed: false }));
      process.exitCode = 1;
    }
  }
}

async function checkExchange(binary, source, destination, {
  localScope, remoteScope, expectSourceTerminal, expectDestinationTerminal,
}) {
  const local = await exchange(source.origin, await pairingCode(binary, source.home), localScope);
  const sourceHasTerminal = local.scopes.includes(previewScope);
  console.log(JSON.stringify({ sourceHasTerminal }));
  if (sourceHasTerminal !== expectSourceTerminal) throw new Error("Unexpected scratch source terminal scope");

  const paired = await pair(source.origin, local.token, destination.id, () => {}, destination.origin);
  let remote;
  try {
    remote = await exchange(paired.remote, paired.credential, remoteScope);
  } catch (error) {
    console.log(JSON.stringify({ destinationHasTerminal: false, exchangeAccepted: false }));
    throw new Error(`Scratch destination exchange failed: ${error.message}`);
  }
  const destinationHasTerminal = remote.scopes.includes(previewScope);
  console.log(JSON.stringify({ destinationHasTerminal, exchangeAccepted: true }));
  if (destinationHasTerminal !== expectDestinationTerminal) {
    throw new Error("Unexpected scratch destination terminal scope");
  }
  if (!destinationHasTerminal) {
    console.log(JSON.stringify({ echoAttempted: false }));
    return;
  }

  const echo = await listen(destination.origin, () => {});
  try {
    if (excluded(echo.port)) throw new Error("OS assigned a reserved port to the echo listener");
    await probeTunnel(destination.origin, remote.token, echo.port, { log: () => {} });
    console.log(JSON.stringify({ echoPassed: true, echoBytes: 64 }));
  } finally {
    echo.close();
  }
}

async function run(binaryPath, mode, boardTestPath) {
  const move = mode === "--move" || mode === "--move-existing" || mode === "--move-track-existing";
  if (!binaryPath?.startsWith("/private/tmp/")) throw new Error("Use an absolute scratch executable path under /private/tmp");
  const binary = await realpath(binaryPath);
  const release = [pin, attachedRelease].find(({ tree }) => binary.endsWith(`/${tree.root}/${tree.executable}`));
  if (!binary.startsWith("/private/tmp/") || !release) {
    throw new Error("Use a verified standalone T3 release extracted under /private/tmp");
  }
  const digest = new Bun.CryptoHasher("sha256").update(await Bun.file(binary).arrayBuffer()).digest("hex");
  if (digest !== release.tree.executableSha256) throw new Error("Scratch executable did not match the verified T3 release");

  const root = await mkdtemp("/private/tmp/ticketry-t3-link.");
  const children = [];
  const reservations = [];
  const stop = () => {
    for (const child of children) child.kill("SIGTERM");
  };
  process.once("SIGINT", stop);
  process.once("SIGTERM", stop);
  try {
    for (const side of ["source", "destination"]) {
      const home = join(root, side);
      const userdata = join(home, "userdata");
      await mkdir(userdata, { recursive: true, mode: 0o700 });
      const providerInstances = Object.fromEntries(
        ["codex", "claudeAgent", "cursor", "opencode", "muse", "kiro", "fx", "pi"].map((driver) =>
          [driver, { driver, enabled: false }],
        ),
      );
      if (move && side === "source") {
        providerInstances.claudeAgent = {
          driver: "claudeAgent",
          enabled: true,
          config: {
            homePath: join(home, "claude-fixture"),
            binaryPath: join(home, "no-provider-executable"),
          },
        };
      }
      await writeFile(join(userdata, "settings.json"), JSON.stringify({
        linkedEnvironmentsEnabled: true, providerInstances,
      }), { mode: 0o600 });
      const { socket, port } = await reservePort();
      const origin = `http://${loopback}:${port}`;
      reservations.push({ socket, port, origin, home });
      if (excluded(port)) throw new Error("OS assigned a reserved T3 port");
    }
    const [source, destination] = reservations;
    for (const { socket, port, home } of reservations) {
      console.log(`Scratch T3: ${loopback}:${port} in ${home}`);
      await new Promise((resolve) => socket.close(resolve));
      children.push(t3(binary, home, ["serve", "--port", String(port), "--host", loopback, "--no-browser"]));
    }
    for (const [index, side] of reservations.entries()) {
      await ownListener(children[index], side.port);
      const info = await waitForDescriptor(side.origin);
      if (!info.environmentId || info.serverVersion !== release.version ||
          info.orchestrationProtocolVersion !== release.protocol) {
        throw new Error("Unexpected scratch descriptor");
      }
      side.id = info.environmentId;
    }
    if (source.id === destination.id) throw new Error("Scratch environments have the same identity");

    if (move || boardTestPath) {
      await linkDirection(binary, source, destination);
      await linkDirection(binary, destination, source);
    }
    if (boardTestPath) {
      await checkBoard({ binary, root, source, destination, pairingCode, testPath: boardTestPath, children });
      return;
    }
    if (move) {
      await checkMove({
        binary, root, source, destination, t3, pairingCode,
        existing: mode !== "--move", trackExisting: mode === "--move-track-existing",
      });
      return;
    }

    for (const [from, to] of [[source, destination], [destination, source]]) {
      console.log(`Scratch direction ${from.port} to ${to.port}`);
      try {
        await checkDirection(binary, from, to);
      } catch (error) {
        console.error(error instanceof SyntaxError ? "Invalid scratch CLI response" : error.message);
        console.log(JSON.stringify({ echoPassed: false }));
        process.exitCode = 1;
      }
    }
  } finally {
    for (const { socket } of reservations) if (socket.listening) socket.close();
    stop();
    const forceStop = setTimeout(() => {
      for (const child of children) if (child.exitCode === null) child.kill("SIGKILL");
    }, 3000);
    await Promise.all(children.map((child) => child.exited));
    clearTimeout(forceStop);
    process.removeListener("SIGINT", stop);
    process.removeListener("SIGTERM", stop);
    await rm(root, { recursive: true, force: true });
  }
}

const [mode, binaryPath, boardTestPath, ...extra] = process.argv.slice(2);
if (!binaryPath || extra.length || (mode === "--board" ? !boardTestPath :
    boardTestPath || !["--live", "--move", "--move-existing", "--move-track-existing"].includes(mode))) {
  console.error("Usage: bun scripts/t3-multi-device-proof/scratch-link.mjs --live|--move|--move-existing|--move-track-existing /private/tmp/<release>/t3");
  console.error("       bun scripts/t3-multi-device-proof/scratch-link.mjs --board /private/tmp/<release>/t3 /absolute/board_sync_tracer-<hash>");
  process.exitCode = 2;
} else {
  try {
    await run(binaryPath, mode, boardTestPath);
  } catch (error) {
    console.error(error instanceof SyntaxError ? "Invalid scratch CLI response" : error.message);
    process.exitCode = 1;
  }
}
