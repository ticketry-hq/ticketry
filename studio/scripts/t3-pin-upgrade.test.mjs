// The pin upgrade's pure parts (D-49): no network, no t3.

import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

import {
  carriedOverPin, endpointFile, guardedWrapper, mobileFacts, parseCodesign, parseSha256Sums, pinJson,
  proven, refuseProductPaths, releaseFor, restoringOnFailure, rewritePhoneAppPin, sidecarHome,
  skipReasons, threadsFromEvidence,
} from "./t3-pin-upgrade.mjs";

const repository = fileURLToPath(new URL("../..", import.meta.url));
const committedText = fs.readFileSync(path.join(repository, "config/t3-pin.json"), "utf8");
const committed = JSON.parse(committedText);
const phonePinSource = fs.readFileSync(
  path.join(repository, "studio/src-tauri/crates/execution/ticketry-chat-host/src/phone_app_pin.rs"),
  "utf8",
);

/** What t3-pin-inspect printed for the 0.1.14 archive. */
const inspected = {
  bytes: committed.asset.bytes,
  sha256: committed.asset.sha256,
  root: committed.tree.root,
  files: committed.tree.files,
  directories: committed.tree.directories,
  treeBytes: committed.tree.bytes,
  digest: committed.tree.digest,
  executableSha256: committed.tree.executableSha256,
};

test("SHA256SUMS lines parse; anything else is refused", () => {
  const sha = "3c81a83ff430ab595097d573b78adeb4b2106b981bba0ea1f8d138af7c7260ab";
  const sums = parseSha256Sums(`${sha.toUpperCase()}  t3-0.1.14-darwin-arm64.tar.gz\n${"0".repeat(64)} *other.zip\n\n`);
  assert.equal(sums.get("t3-0.1.14-darwin-arm64.tar.gz"), sha);
  assert.equal(sums.get("other.zip"), "0".repeat(64));
  assert.throws(() => parseSha256Sums("abc  t3.tar.gz"), /malformed/);
  assert.throws(() => parseSha256Sums(`${sha}  a\n${sha}  a`), /duplicate/);
});

test("the release names follow the version", () => {
  assert.deepEqual(releaseFor("0.1.14"), {
    name: committed.asset.name,
    url: committed.asset.url,
    sumsUrl: "https://github.com/pingdotgg/t3code/releases/download/v0.1.14/SHA256SUMS",
    root: committed.tree.root,
  });
  assert.throws(() => releaseFor("0.1.14/../x"), /not a release version/);
});

test("0.1.14's inputs give config/t3-pin.json byte for byte", () => {
  const text = pinJson({
    version: "0.1.14",
    commit: committed.commit,
    provenanceCommit: committed.provenanceCommit,
    protocol: committed.protocol,
    migration: committed.migration,
    inspected,
    teamId: committed.signing.teamId,
  });
  assert.equal(text, committedText);
});

test("--inspect-only carries the committed facts over and equals the file", () => {
  assert.equal(carriedOverPin(committed, "0.1.14", inspected, committed.signing.teamId), committedText);
  assert.throws(() => carriedOverPin(committed, "0.1.15", inspected, "X"), /root/);
});

test("codesign output gives the team, the hardened runtime and entitlement keys", () => {
  const output = [
    "Executable=/x/t3",
    "CodeDirectory v=20500 size=1 flags=0x10000(runtime) hashes=1+7 location=embedded",
    "TeamIdentifier=ARK85ZXQ4Z",
    "[Dict]",
    "\t[Key] com.apple.security.cs.allow-jit",
    "\t[Key] com.apple.security.cs.allow-unsigned-executable-memory",
  ].join("\n");
  assert.deepEqual(parseCodesign(output), {
    teamId: "ARK85ZXQ4Z",
    hardenedRuntime: true,
    entitlements: ["com.apple.security.cs.allow-jit", "com.apple.security.cs.allow-unsigned-executable-memory"],
  });
  assert.equal(parseCodesign("CodeDirectory v=1 flags=0x2(adhoc)\nTeamIdentifier=not set").hardenedRuntime, false);
});

test("the skip detector flags SKIPPED, 0 passed, a missing variable and empty evidence", () => {
  const ran = "running 3 tests\ntest result: ok. 3 passed; 0 failed";
  assert.deepEqual(skipReasons({ output: ran }), []);
  assert.deepEqual(skipReasons({ output: "SKIPPED: no endpoint file\n1 passed" }), ["a SKIPPED line"]);
  assert.deepEqual(skipReasons({ output: "TICKETRY_T3_LIVE_* not set; skipped\ntest result: ok. 1 passed" }), ["a SKIPPED line"]);
  assert.deepEqual(skipReasons({ output: "running 0 tests\ntest result: ok. 0 passed; 0 failed" }), ["a run with 0 passed"]);
  assert.deepEqual(
    skipReasons({ output: `running 0 tests\ntest result: ok. 0 passed\n${ran}` }),
    [],
    "a filtered-out test binary beside one that ran",
  );
  assert.deepEqual(skipReasons({ output: ran, variables: { A: "1" }, required: ["A", "B"] }), ["missing variable B"]);
  assert.deepEqual(skipReasons({ output: ran, evidence: "  \n" }), ["a missing or empty evidence file"]);
  assert.deepEqual(skipReasons({ output: ran, evidence: null }), ["a missing or empty evidence file"]);
  assert.deepEqual(skipReasons({ output: ran, evidence: '{"ok":true}\n' }), []);
  const accepted = "Ticketry agent-chat desktop acceptance passed.";
  assert.deepEqual(skipReasons({ output: accepted, passLine: /acceptance passed\./ }), []);
  assert.deepEqual(skipReasons({ output: "done", passLine: /acceptance passed\./ }), ["a run with 0 passed"]);
});

test("the PHONE_APP_PIN rewrite changes only its values and its source's tag", () => {
  const rewritten = rewritePhoneAppPin(phonePinSource, { server: "0.1.15", protocol: 3, appVersion: "2.6.0" });
  const before = phonePinSource.split("\n");
  const after = rewritten.split("\n");
  assert.equal(after.length, before.length);
  const changed = after.filter((line, index) => line !== before[index]);
  assert.deepEqual(changed, [
    '    checked_for_server: "0.1.15",',
    "    protocol: 3,",
    '    app_version_in_source: "2.6.0",',
    '    source: "t3code v0.1.15: apps/mobile/app.config.ts, \\',
  ]);
  assert.equal(rewritePhoneAppPin(rewritten, { server: "0.1.16", protocol: 3, appVersion: "2.6.0" }).includes("t3code v0.1.16:"), true);
  assert.throws(() => rewritePhoneAppPin("no pin here", { server: "1.0.0", protocol: 1, appVersion: "1" }), /expected one/);
  for (const bad of [{ appVersion: undefined }, { appVersion: "x y" }, { protocol: Number.NaN }, { server: "next" }]) {
    assert.throws(() => rewritePhoneAppPin(phonePinSource, { server: "0.1.15", protocol: 3, appVersion: "2.6.0", ...bad }), /not a/);
  }
});

test("the mobile facts come from the version field and the protocol constant, or throw", () => {
  const appConfig = 'export default { name: "T3", runtimeVersion: "1.0.0", version: "2.6.0", ios: { buildNumber: "12" } };';
  const contracts = "export const ORCHESTRATION_PROTOCOL_VERSION = 3;\nexport const ORCHESTRATION_PROTOCOL_VERSION_TEXT = \"3\";";
  const imported = 'import { ORCHESTRATION_PROTOCOL_VERSION } from "@t3/contracts";\n// checked since 2025\n';
  assert.deepEqual(mobileFacts({ appConfig, compatibility: imported, contracts }), { appVersion: "2.6.0", protocol: 3 });
  const local = "const ORCHESTRATION_PROTOCOL_VERSION = 4;";
  assert.deepEqual(mobileFacts({ appConfig, compatibility: local, contracts }).protocol, 4);
  assert.throws(() => mobileFacts({ appConfig: "export default {}", compatibility: imported, contracts }), /no version/);
  assert.throws(() => mobileFacts({ appConfig, compatibility: "// 404: Not Found", contracts }), /no longer checks/);
  assert.throws(() => mobileFacts({ appConfig, compatibility: imported, contracts: "404: Not Found" }), /not a number/);
});

test("0B's evidence is read once its run has written it", () => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), "t3-pin-proven-"));
  const evidenceFile = path.join(folder, "g1-evidence.ndjson");
  const writes = () => {
    fs.writeFileSync(evidenceFile, '{"check":"smoke"}\n');
    return { code: 0, output: "test result: ok. 1 passed" };
  };
  assert.equal(proven("0B", "cargo", [], { check: { evidenceFile } }, writes), "0B: passed");
  fs.rmSync(evidenceFile);
  const writesNothing = () => ({ code: 0, output: "test result: ok. 1 passed" });
  assert.throws(() => proven("0B", "cargo", [], { check: { evidenceFile } }, writesNothing), /missing or empty evidence/);
  fs.rmSync(folder, { recursive: true });
});

test("a failed step puts both pins back; a passing run keeps them", async () => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), "t3-pin-restore-"));
  const files = ["pin.json", "phone.rs"].map((name) => path.join(folder, name));
  files.forEach((file) => fs.writeFileSync(file, "before"));
  await assert.rejects(restoringOnFailure(files, async () => {
    files.forEach((file) => fs.writeFileSync(file, "after"));
    throw new Error("step 6 failed");
  }), /step 6 failed/);
  assert.deepEqual(files.map((file) => fs.readFileSync(file, "utf8")), ["before", "before"]);
  assert.equal(await restoringOnFailure(files, async () => {
    files.forEach((file) => fs.writeFileSync(file, "after"));
    return "ok";
  }), "ok");
  assert.deepEqual(files.map((file) => fs.readFileSync(file, "utf8")), ["after", "after"]);
  fs.rmSync(folder, { recursive: true });
});

test("0C uses the home 0A/0B's sidecar serves and 0B's two threads", () => {
  assert.equal(sidecarHome("/tmp/s/data"), "/tmp/s/data/chat-host/t3-home");
  const rows = [
    { check: "F7-setup", detail: {} },
    { check: "launch-pair", detail: { threads: ["old-a", "old-b"] } },
    { check: "launch-pair", detail: { threads: ["thread-a", "thread-b"] } },
  ].map((row) => JSON.stringify(row)).join("\n");
  assert.deepEqual(threadsFromEvidence(`${rows}\n`), ["thread-a", "thread-b"]);
  assert.throws(() => threadsFromEvidence('{"check":"smoke"}\n'), /--threads/);
  assert.throws(() => threadsFromEvidence(""), /--threads/);
});

test("product data directories, T3 homes and other ports are refused", () => {
  const home = "/Users/someone";
  for (const dataDir of [`${home}/.config/ticketry`, `${home}/.config/ticketry-pocock/x`, `${home}/.t3`, `${home}/Library/Application Support/Ticketry`]) {
    assert.throws(() => refuseProductPaths({ dataDir, port: 47337, home }), /scratch data directory/, dataDir);
  }
  assert.throws(() => refuseProductPaths({ dataDir: "/tmp/scratch", port: 3773, home }), /port/);
  assert.equal(refuseProductPaths({ dataDir: "/tmp/scratch/data", port: 47338, home }), "/tmp/scratch/data");
});

test("the guarded wrapper refuses homes outside the scratch folder", () => {
  const script = guardedWrapper("/tmp/s/signing/t3-0.1.14-darwin-arm64/t3", "/tmp/s");
  assert.match(script, /^#!\/bin\/sh\n/);
  assert.match(script, /scratch='\/tmp\/s'/);
  assert.match(script, /"\$scratch"\/\*\) ;; \*\) .*exit 64/);
  assert.match(script, /exec '\/tmp\/s\/signing\/t3-0.1.14-darwin-arm64\/t3' "\$@"/);
});

test("the endpoint file has dev_endpoint.rs's fields and two threads", () => {
  const text = endpointFile({
    origin: "http://127.0.0.1:47337",
    environmentId: "env-1",
    threads: ["a", "b"],
    bearerTokenFile: "/tmp/s/bearer-token",
    pairingCommand: ["/tmp/s/t3-guarded", "auth", "pairing", "create", "--json"],
  });
  assert.deepEqual(Object.keys(JSON.parse(text)), ["origin", "environmentId", "threads", "bearerTokenFile", "pairingCommand"]);
  assert.deepEqual(JSON.parse(text).threads, { "run-1": "a", "run-2": "b" });
  assert.throws(() => endpointFile({ threads: ["a"] }), /exactly two/);
});
