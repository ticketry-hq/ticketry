import { expect, test } from "bun:test";
import { createHash } from "node:crypto";
import { chmod, copyFile, mkdir, mkdtemp, readFile, readdir, rm, stat, symlink, writeFile } from "node:fs/promises";
import { basename, join } from "node:path";
import { fileURLToPath } from "node:url";
import { boardListeners, countBoardListeners } from "./acceptance-listener.mjs";

const cli = fileURLToPath(new URL("./acceptance.mjs", import.meta.url));
const uuid = "47efb03e-9cae-4b05-8b1b-b8760d4ad54e";
const head = "0a1c17cbfdefab72d13bca969df1a76af0dc9eae";
const sha = (bytes) => createHash("sha256").update(bytes).digest("hex");

function run(...args) {
  const result = Bun.spawnSync([process.execPath, cli, ...args]);
  return { code: result.exitCode, stdout: result.stdout.toString(), stderr: result.stderr.toString() };
}

async function fixture(use) {
  const root = await mkdtemp("/private/tmp/cdn3623-test.");
  try {
    await use(root);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
}

function preflight(archive, expected, role = "A") {
  return run("preflight", role, uuid, head, "pocock", expected, archive);
}

test("list is side-effect free and lists fixed cases with the final checks last", () => {
  const result = run("list");
  expect(result.code).toBe(0);
  const catalog = JSON.parse(result.stdout);
  expect(catalog.map(({ id }) => id)).toEqual([
    "board-sync", "live-chat", "move", "remote-launch", "window-close", "leave-remove-conflict",
    "retry-and-clone", "remote-workflow", "version-recovery", "signed-login-update",
  ]);
  expect(run("arbitrary-command", "echo", "private-token").code).toBe(2);
  expect(run("list", "private-token").stderr).not.toContain("private-token");
});

test("listener evidence counts only Board ports and distinguishes public binds", () => {
  expect(countBoardListeners([])).toEqual({ loopback: 0, other: 0 });
  expect(countBoardListeners([
    "127.0.0.1:45191", "*:45192", "[::1]:45193", "127.0.0.1:45194",
    "127.0.0.1:3773", "127.0.0.1:47838",
  ])).toEqual({ loopback: 2, other: 2 });
});

test("listener inspection checks only the owned synthetic process", async () => fixture(async (root) => {
  const folder = join(root, "Ticketry.app", "Contents", "MacOS");
  const executable = join(folder, "ticketry");
  await mkdir(folder, { recursive: true });
  await copyFile("/bin/sleep", executable);
  await chmod(executable, 0o700);
  const child = Bun.spawn([executable, "5"], { stdin: "ignore", stdout: "ignore", stderr: "ignore" });
  try {
    expect(boardListeners(root, String(child.pid))).toEqual({ loopback: 0, other: 0 });
    expect(() => boardListeners(join(root, "other"), String(child.pid))).toThrow("PID does not own");
  } finally {
    child.kill();
    await child.exited;
  }
}));

test("preflight reads a regular scratch artifact, with digests and no paths in evidence", async () => fixture(async (root) => {
  const archive = join(root, "private-name.zip");
  const bytes = "private fixture bytes";
  await writeFile(archive, bytes);
  const result = preflight(archive, sha(bytes));
  expect(result.code).toBe(0);
  expect(await readdir(root)).toEqual([basename(archive)]);
  expect(result.stdout).not.toContain("private");
  expect(JSON.parse(result.stdout)).toMatchObject({
    schema: 1, kind: "preflight", role: "A", run: uuid, sourceCommit: head,
    edition: "pocock", archiveSha256: sha(bytes), harnessSha256: expect.stringMatching(/^[a-f0-9]{64}$/),
  });
  const other = JSON.parse(preflight(archive, sha(bytes), "B").stdout);
  expect(other.role).toBe("B");
  expect(other.harnessSha256).toBe(JSON.parse(result.stdout).harnessSha256);
}));

test("preflight rejects a wrong digest, a symlink and an abbreviated source identity", async () => fixture(async (root) => {
  const archive = join(root, "private-name.zip");
  await writeFile(archive, "fixture");
  const link = join(root, "private-link.zip");
  await symlink(archive, link);
  expect(preflight(archive, sha("wrong"))).toEqual({
    code: 1, stdout: "", stderr: "Ticketry archive SHA-256 mismatch\n",
  });
  expect(preflight(link, sha("fixture")).code).toBe(1);
  expect(run("preflight", "B", uuid, head.slice(0, 9), "pocock", sha("fixture"), archive).code).toBe(1);
}));

test("prepare rejects a changed artifact and record refuses a product pass using preflight alone", async () => fixture(async (root) => {
  const archive = join(root, "Ticketry.zip");
  const path = join(root, "preflight.json");
  await writeFile(archive, "fixture");
  await writeFile(path, preflight(archive, sha("fixture")).stdout);
  await writeFile(archive, "changed");
  expect(run("prepare", path, archive).stderr).toBe("Ticketry archive SHA-256 mismatch\n");
  const invalid = run("record", path, "live-chat", "A-to-B", "0.1.15", "lan", "pass", "pass", "pass");
  expect(invalid.code).toBe(1);
  const pending = run("record", path, "live-chat", "A-to-B", "unknown", "unknown", "not-run", "blocked", "not-run");
  expect(pending.code).toBe(0);
  expect(JSON.parse(pending.stdout).status).toBe("blocked");
  expect(run("record", path, "live-chat", "local", "unknown", "unknown", "not-run", "not-run", "not-run").code).toBe(1);
  expect(run("record", path, "live-chat", "A-to-B", "unknown", "unknown", "pass").code).toBe(1);
}));

test("prepare stages a synthetic app without running it and records only allowed fields", async () => fixture(async (root) => {
  const app = join(root, "Ticketry.app");
  const macos = join(app, "Contents", "MacOS");
  const archive = join(root, "Ticketry.zip");
  const preflightPath = join(root, "preflight.json");
  const binary = join(macos, "ticketry");
  const payload = "#!/bin/sh\ntouch should-never-be-run\n";
  await mkdir(macos, { recursive: true });
  await writeFile(binary, payload);
  await chmod(binary, 0o700);
  await writeFile(join(app, "Contents", "Info.plist"), `<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict><key>CFBundleExecutable</key><string>ticketry</string>
<key>CFBundleShortVersionString</key><string>0.2.0</string></dict></plist>`);
  expect(Bun.spawnSync(["/usr/bin/ditto", "-c", "-k", "--keepParent", app, archive]).exitCode).toBe(0);
  await writeFile(preflightPath, preflight(archive, sha(await readFile(archive)), "B").stdout);
  const prepared = run("prepare", preflightPath, archive);
  expect(prepared.code).toBe(0);
  const profile = prepared.stdout.trim();
  expect(profile).toMatch(/^\/private\/tmp\/cdn3623\.[a-zA-Z0-9]+$/);
  try {
    expect((await readdir(profile)).sort()).toEqual(["Ticketry.app", "data", "home", "provenance.json", "runtime", "tmux"]);
    expect((await stat(join(profile, "data"))).mode & 0o777).toBe(0o700);
    const provenance = join(profile, "provenance.json");
    const receipt = JSON.parse(await readFile(provenance, "utf8"));
    expect(receipt).toMatchObject({ kind: "prepared", role: "B", appVersion: "0.2.0", executableSha256: sha(payload) });

    await writeFile(provenance, JSON.stringify({ ...receipt, note: "/path/to/private-data?token=private-value" }));
    const result = run("record", provenance, "move", "A-to-B", "0.1.15", "lan", "pass", "fail", "blocked", "not-run");
    expect(result.code).toBe(0);
    expect(result.stdout).not.toContain("private");
    expect(JSON.parse(result.stdout)).toMatchObject({
      type: "operator-observation", status: "fail", case: "move", direction: "A-to-B",
      checks: { "fresh-chat-has-original-link-and-scoped-tools": "fail" }, provenance: receipt,
    });
    await writeFile(provenance, JSON.stringify({ ...receipt, harnessSha256: sha("other version") }));
    expect(run("record", provenance, "move", "A-to-B", "0.1.15", "lan", "pass", "pass", "pass", "pass").code).toBe(1);
  } finally {
    await rm(profile, { recursive: true, force: true });
  }
}));
