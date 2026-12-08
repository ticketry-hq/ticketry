// The pin upgrade's pure parts (D-49): no network, no t3.

import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

import {
  carriedOverPin, endpointFile, guardedWrapper, parseCodesign, parseSha256Sums, pinJson,
  refuseProductPaths, releaseFor, rewritePhoneAppPin, skipReasons,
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

test("the PHONE_APP_PIN rewrite changes only its three values", () => {
  const rewritten = rewritePhoneAppPin(phonePinSource, { server: "0.1.15", protocol: 3, appVersion: "2.6.0" });
  const before = phonePinSource.split("\n");
  const after = rewritten.split("\n");
  assert.equal(after.length, before.length);
  const changed = after.filter((line, index) => line !== before[index]);
  assert.deepEqual(changed, [
    '    checked_for_server: "0.1.15",',
    "    protocol: 3,",
    '    app_version_in_source: "2.6.0",',
  ]);
  assert.throws(() => rewritePhoneAppPin("no pin here", { server: "1", protocol: 1, appVersion: "1" }), /expected one/);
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
