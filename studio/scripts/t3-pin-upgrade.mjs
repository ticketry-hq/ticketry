#!/usr/bin/env node
// Moves the T3 pin to a new release and reruns the Phase 0 checks (D-49).
// Run by a person, never in CI, always on a scratch data directory and a
// scratch port (47337–47339), never the user's.
//
//   bun run --cwd studio t3:pin-upgrade -- <version> --commit <sha> \
//     --provenance <sha> [--threads <id>,<id>] [--port 47337]
//   bun run --cwd studio t3:pin-upgrade -- --inspect-only <version>
//
// --inspect-only runs steps 1–3, runs nothing from the archive, writes nothing
// outside its scratch folder and prints the pin it would write. A full run
// writes the two pins before step 6 (the crates compile them in) and puts
// both back if any later step fails. 0C and the pairing round trip use the
// sidecar 0A/0B leave on the port and its home; the two threads come from
// 0B's evidence unless --threads names them. The pure parts live in
// t3-pin-upgrade-facts.mjs; this file does the I/O.

import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import readline from "node:readline/promises";
import { fileURLToPath } from "node:url";

import {
  carriedOverPin, endpointFile, guardedWrapper, mobileFacts, parseCodesign, parseSha256Sums, pinJson,
  refuseProductPaths, releaseFor, restoringOnFailure, rewritePhoneAppPin, sidecarHome, skipReasons,
  threadsFromEvidence,
} from "./t3-pin-upgrade-facts.mjs";

export * from "./t3-pin-upgrade-facts.mjs";

const studio = fileURLToPath(new URL("..", import.meta.url));
const repository = path.dirname(studio);
const tauri = path.join(studio, "src-tauri");
const pinFile = path.join(repository, "config", "t3-pin.json");
const phonePinFile = path.join(tauri, "crates/execution/ticketry-chat-host/src/phone_app_pin.rs");
const reportFolder = path.join(repository, "docs/plans/2026-12-07-t3-chat-host-phase0/pin-upgrades");
const MOBILE_SOURCE = "https://raw.githubusercontent.com/pingdotgg/t3code";

function parseArguments(argv) {
  const options = { port: 47337 };
  const rest = [...argv];
  while (rest.length) {
    const argument = rest.shift();
    if (argument === "--inspect-only") options.inspectOnly = true;
    else if (argument === "--threads") options.threads = rest.shift()?.split(",").filter(Boolean);
    else if (argument === "--commit") options.commit = rest.shift();
    else if (argument === "--provenance") options.provenance = rest.shift();
    else if (argument === "--port") options.port = Number(rest.shift());
    else if (!options.version) options.version = argument;
    else throw new Error(`unknown argument: ${argument}`);
  }
  if (!options.version) throw new Error("a version is required");
  if (!options.inspectOnly && !(options.commit && options.provenance)) {
    throw new Error("a full run needs --commit and --provenance");
  }
  return options;
}

async function download(url, file) {
  const response = await fetch(url, { redirect: "follow" });
  if (!response.ok) throw new Error(`${url}: HTTP ${response.status}`);
  fs.writeFileSync(file, Buffer.from(await response.arrayBuffer()));
}

function run(command, args, options = {}) {
  const result = spawnSync(command, args, { encoding: "utf8", maxBuffer: 1 << 28, ...options });
  if (result.error) throw result.error;
  return { code: result.status, output: `${result.stdout ?? ""}${result.stderr ?? ""}`, stdout: result.stdout ?? "" };
}

/** Steps 1–3: fetch and check, inspect with the crate's own code, check signing. */
async function inspectRelease(version, scratch, committed) {
  const release = releaseFor(version);
  const sumsFile = path.join(scratch, "SHA256SUMS");
  const archive = path.join(scratch, release.name);
  await download(release.sumsUrl, sumsFile);
  await download(release.url, archive);
  const listed = parseSha256Sums(fs.readFileSync(sumsFile, "utf8")).get(release.name);
  const actual = createHash("sha256").update(fs.readFileSync(archive)).digest("hex");
  if (listed !== actual) throw new Error(`step 1: ${release.name} hashes to ${actual}, SHA256SUMS says ${listed}`);
  const inspector = run("cargo", ["run", "--quiet", "-p", "ticketry-dev-tools", "--bin", "t3-pin-inspect", "--", archive, release.root], { cwd: tauri });
  if (inspector.code !== 0) throw new Error(`step 2: t3-pin-inspect refused the archive\n${inspector.output}`);
  const inspected = JSON.parse(inspector.stdout);
  const unpacked = path.join(scratch, "signing");
  fs.mkdirSync(unpacked, { mode: 0o700 });
  if (run("tar", ["-xzf", archive, "-C", unpacked]).code !== 0) throw new Error("step 3: could not unpack for codesign");
  const signing = checkSigning(path.join(unpacked, release.root), committed.signing.teamId);
  return { release, archive, inspected, teamId: signing.teamId, root: path.join(unpacked, release.root) };
}

function codeFiles(root) {
  const found = [];
  for (const entry of fs.readdirSync(root, { withFileTypes: true, recursive: true })) {
    const file = path.join(entry.parentPath, entry.name);
    if (!entry.isFile()) continue;
    if (/\.(node|dylib)$/.test(entry.name) || (fs.statSync(file).mode & 0o111) !== 0) found.push(file);
  }
  return found;
}

function checkSigning(root, teamId) {
  const entitlements = new Set();
  for (const file of codeFiles(root)) {
    const facts = parseCodesign(run("codesign", ["-dv", "--entitlements", "-", file]).output);
    const name = path.relative(root, file);
    if (facts.teamId !== teamId) throw new Error(`step 3: ${name} is signed by ${facts.teamId}, the pin says ${teamId}`);
    if (!facts.hardenedRuntime) throw new Error(`step 3: ${name} lacks the hardened runtime`);
    facts.entitlements.forEach((key) => entitlements.add(`${name}: ${key}`));
  }
  console.log(`step 3: signing ok (${teamId}); entitlements:\n  ${[...entitlements].join("\n  ") || "none"}`);
  return { teamId };
}

/** The descriptor of whatever serves `port`, or null. */
async function descriptorOn(port) {
  try {
    const response = await fetch(`http://127.0.0.1:${port}/.well-known/t3/environment`);
    return response.ok ? await response.json() : null;
  } catch {
    return null;
  }
}

/** Starts `serve` on a free `port` with `home` and resolves once its descriptor answers. */
async function startServe(wrapper, home, port) {
  if (await descriptorOn(port)) throw new Error(`port ${port} is already served; stop that t3 first`);
  const child = spawn(wrapper, ["serve", "--port", String(port), "--host", "127.0.0.1", "--base-dir", home], {
    env: { ...process.env, T3CODE_HOME: home, T3CODE_TELEMETRY_ENABLED: "false" },
    stdio: ["ignore", "ignore", "inherit"],
  });
  const exited = new Promise((resolve) => child.once("exit", resolve));
  const stop = async () => {
    if (child.exitCode === null && child.signalCode === null) child.kill("SIGTERM");
    await exited;
  };
  for (let attempt = 0; attempt < 120; attempt += 1) {
    const descriptor = await descriptorOn(port);
    if (descriptor) return { stop, descriptor };
    await new Promise((resolve) => setTimeout(resolve, 500));
  }
  await stop();
  throw new Error("the new t3 never answered its descriptor");
}

/** The sidecar 0A/0B left on `port` serving `home`, or a new one when none answers. */
async function sidecarFor(wrapper, home, port) {
  const descriptor = await descriptorOn(port);
  if (descriptor) return { stop: async () => {}, descriptor };
  return startServe(wrapper, home, port);
}

/**
 * Runs one step-6 check and fails on any skip. `check.evidenceFile` is read
 * only after the run has ended, since the run is what writes it.
 */
export function proven(label, command, args, { check = {}, ...options } = {}, runner = run) {
  console.log(`step 6: ${label}`);
  const result = runner(command, args, { cwd: tauri, ...options });
  process.stdout.write(result.output);
  const { evidenceFile, ...facts } = check;
  const evidence = evidenceFile === undefined ? undefined : fs.existsSync(evidenceFile) ? fs.readFileSync(evidenceFile, "utf8") : null;
  const reasons = skipReasons({ output: result.output, ...facts, evidence });
  if (result.code !== 0 || reasons.length) throw new Error(`step 6 failed (${label}): exit ${result.code}; ${reasons.join(", ")}`);
  return `${label}: passed`;
}

async function confirmPhone(version, serverProtocol) {
  const read = async (file) => {
    const response = await fetch(`${MOBILE_SOURCE}/v${version}/${file}`);
    if (!response.ok) throw new Error(`step 5: ${file} at v${version}: HTTP ${response.status}`);
    return response.text();
  };
  const { appVersion, protocol } = mobileFacts({
    appConfig: await read("apps/mobile/app.config.ts"),
    compatibility: await read("packages/client-runtime/src/connection/compatibility.ts"),
    contracts: await read("packages/contracts/src/environment.ts"),
  });
  console.log(`step 5: mobile client ${appVersion} speaks protocol ${protocol}; the server speaks ${serverProtocol}`);
  if (protocol !== serverProtocol) throw new Error("step 5: the phone app's protocol differs from the server's");
  const prompt = readline.createInterface({ input: process.stdin, output: process.stdout });
  const typed = await prompt.question("Type the mobile protocol to confirm: ");
  prompt.close();
  if (Number(typed.trim()) !== protocol) throw new Error("step 5: not confirmed");
  return { appVersion, protocol };
}

async function fullRun(options, scratch, committed, inspected) {
  const data = path.join(scratch, "data");
  refuseProductPaths({ dataDir: data, port: options.port, home: os.homedir() });
  fs.mkdirSync(data, { recursive: true, mode: 0o700 });
  const probeHome = path.join(scratch, "t3-home");
  fs.mkdirSync(probeHome, { recursive: true, mode: 0o700 });
  const binary = path.join(inspected.root, "t3");
  const wrapper = path.join(scratch, "t3-guarded");
  fs.writeFileSync(wrapper, guardedWrapper(binary, scratch), { mode: 0o700 });
  const first = await startServe(wrapper, probeHome, options.port);
  await first.stop();
  const { orchestrationProtocolVersion: protocol, databaseMigration: migration } = first.descriptor;
  console.log(`step 4: protocol ${protocol}, migration ${migration}`);
  const phone = await confirmPhone(options.version, protocol);
  return restoringOnFailure([pinFile, phonePinFile], async () => {
    fs.writeFileSync(pinFile, pinJson({
      version: options.version, commit: options.commit, provenanceCommit: options.provenance,
      protocol, migration, inspected: inspected.inspected, teamId: inspected.teamId,
    }));
    fs.writeFileSync(phonePinFile, rewritePhoneAppPin(fs.readFileSync(phonePinFile, "utf8"), {
      server: options.version, protocol: phone.protocol, appVersion: phone.appVersion,
    }));
    return checkUpgrade(options, scratch, { data, wrapper, binary });
  });
}

/** Step 6: 0A–0C and Phase 4's checks against the new executable. */
async function checkUpgrade(options, scratch, { data, wrapper, binary }) {
  const live = {
    TICKETRY_T3_LIVE_EXECUTABLE: wrapper, TICKETRY_T3_LIVE_DATA_DIR: data,
    TICKETRY_T3_LIVE_PORT: String(options.port), TICKETRY_T3_LIVE_BINARY: binary,
  };
  const evidence = path.join(scratch, "g1-evidence.ndjson");
  const g1 = { ...live, TICKETRY_G1_EVIDENCE: evidence, TICKETRY_G1_T3_BINARY: binary };
  const g1Required = ["TICKETRY_G1_HOOK", "TICKETRY_G1_PROVIDER", ...Object.keys(g1)];
  const environment = (extra) => ({ env: { ...process.env, ...extra } });
  const results = [
    proven("0A live sidecar", "cargo", ["test", "-p", "ticketry-chat-host", "--test", "live_sidecar", "--", "--ignored", "--nocapture"], environment(live)),
    ...["claude_", "codex_"].map((filter) => proven(`0A recovery ${filter}`, "cargo", ["test", "-p", "ticketry-chat-host", "--features", "test-checkpoints", "--test", "pinned_t3_recovery", "--", "--ignored", "--nocapture", "--test-threads=1", filter], environment(live))),
  ];
  const g1Variables = { ...process.env, ...g1 };
  results.push(proven("0B G1 gate", "cargo", ["test", "-p", "ticketry", "--test", "chat_host_g1_live", "--", "--ignored", "--nocapture", "--test-threads=1"], {
    ...environment(g1), check: { variables: g1Variables, required: g1Required, evidenceFile: evidence },
  }));
  const threads = options.threads ?? threadsFromEvidence(fs.readFileSync(evidence, "utf8"));
  // 0A and 0B leave their sidecar on the port; 0C and the pairing round
  // trip use it and the home it serves, never a second server.
  const home = sidecarHome(data);
  const t3 = { env: { ...process.env, T3CODE_HOME: home } };
  const serve = await sidecarFor(wrapper, home, options.port);
  try {
    const issued = JSON.parse(run(wrapper, ["auth", "session", "issue", "--json", "--ttl", "1h", "--label", "ticketry-pin-upgrade", "--scope", "orchestration:read", "--scope", "orchestration:operate", "--base-dir", home], t3).stdout);
    const tokenFile = path.join(scratch, "bearer-token");
    fs.writeFileSync(tokenFile, issued.token, { mode: 0o600 });
    const endpoint = path.join(scratch, "dev-endpoint.json");
    fs.writeFileSync(endpoint, endpointFile({
      origin: `http://127.0.0.1:${options.port}`, environmentId: serve.descriptor.environmentId, threads,
      bearerTokenFile: tokenFile, pairingCommand: [wrapper, "auth", "pairing", "create", "--json", "--base-dir", home],
    }), { mode: 0o600 });
    results.push(proven("0C chat tabs", "bun", ["run", "--cwd", studio, "test:e2e:desktop:agent-chat"], {
      ...environment({ TICKETRY_AGENT_CHAT_DEV: endpoint }), check: { passLine: /acceptance passed\./ },
    }));
    results.push(pairingRoundTrip(wrapper, home));
  } finally {
    await serve.stop();
  }
  results.push(proven("Phase 4 chat-host phone_", "cargo", ["test", "-p", "ticketry-chat-host", "phone_"]));
  results.push(proven("Phase 4 desktop phone_", "cargo", ["test", "-p", "ticketry-desktop", "--features", "agent-chat", "phone_"]));
  results.push(proven("Phase 4 page", "bun", ["run", "--cwd", studio, "test", "src/features/phone-pairing", "src/test/overhaulPhonePairingAcceptance.test.tsx"]));
  return results;
}

function pairingRoundTrip(wrapper, home) {
  const cli = (...args) => run(wrapper, [...args, "--base-dir", home], { env: { ...process.env, T3CODE_HOME: home } });
  const created = JSON.parse(cli("auth", "pairing", "create", "--json", "--ttl", "5m", "--label", "ticketry-phone").stdout);
  const id = created.id ?? created.pairingId;
  if (!cli("auth", "pairing", "list", "--json").stdout.includes(id)) throw new Error("step 6: the pairing is not listed");
  cli("auth", "pairing", "revoke", id);
  if (cli("auth", "pairing", "list", "--json").stdout.includes(id)) throw new Error("step 6: the pairing was not revoked");
  return "Phase 4 CLI pairing round trip: passed";
}

const NOT_AUTOMATED = [
  "a look at the chat chrome in a chat tab",
  "the source diff of continueThreadsAfterServerUpdate",
  "the real-phone cases: not run (user decision, Phase 4)",
];

async function main() {
  const options = parseArguments(process.argv.slice(2));
  const committed = JSON.parse(fs.readFileSync(pinFile, "utf8"));
  const scratch = fs.mkdtempSync(path.join(os.tmpdir(), `t3-pin-${options.version}-`));
  console.log(`scratch folder: ${scratch}`);
  const inspected = await inspectRelease(options.version, scratch, committed);
  if (options.inspectOnly) {
    process.stdout.write(carriedOverPin(committed, options.version, inspected.inspected, inspected.teamId));
    return;
  }
  const results = await fullRun(options, scratch, committed, inspected);
  console.log(`step 7: not automated:\n  ${NOT_AUTOMATED.join("\n  ")}`);
  fs.mkdirSync(reportFolder, { recursive: true });
  const report = [`# T3 pin upgrade to ${options.version}`, "", "## Automated", ...results.map((r) => `- ${r}`), "", "## Not automated", ...NOT_AUTOMATED.map((r) => `- ${r}`), ""];
  fs.writeFileSync(path.join(reportFolder, `${options.version}.md`), report.join("\n"));
  console.log(`step 8: wrote pin-upgrades/${options.version}.md`);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  main().catch((error) => {
    console.error(error.message);
    process.exitCode = 1;
  });
}
