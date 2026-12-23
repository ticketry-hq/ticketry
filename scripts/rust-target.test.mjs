import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { once } from "node:events";
import { existsSync, mkdirSync, mkdtempSync, realpathSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { test } from "node:test";
import { setTimeout } from "node:timers/promises";

import { intermediateOutput, parseArguments, processesUsing, runTargetCommand, withCargoLocks } from "./rust-target.mjs";

function targetDirectory(t) {
  const target = realpathSync(mkdtempSync(path.join(tmpdir(), "rust-target-")));
  t.after(() => rmSync(target, { recursive: true, force: true }));
  for (const profile of ["debug", "aarch64-apple-darwin/release"]) {
    for (const name of ["deps", "build", "incremental", ".fingerprint", "bundle/macos/Ticketry.app"]) {
      mkdirSync(path.join(target, profile, name), { recursive: true });
      writeFileSync(path.join(target, profile, name, "file"), "x".repeat(5000));
    }
    writeFileSync(path.join(target, profile, ".cargo-lock"), "");
    writeFileSync(path.join(target, profile, "ticketry"), "binary");
  }
  // Not a Cargo profile, whatever it contains.
  mkdirSync(path.join(target, "notes", "build"), { recursive: true });
  return target;
}

const prune = { command: "prune", limitGb: 20, force: false };
const idle = { inUse: () => [], log: () => {} };

test("prune over the limit removes intermediate output and keeps binaries, bundles and other folders", (t) => {
  const target = targetDirectory(t);
  runTargetCommand({ ...prune, limitGb: 0 }, target, idle);
  assert.deepEqual(intermediateOutput(target), []);
  for (const kept of ["debug/ticketry", "aarch64-apple-darwin/release/ticketry", "aarch64-apple-darwin/release/bundle/macos/Ticketry.app/file", "notes/build"]) {
    assert.ok(existsSync(path.join(target, kept)), `${kept} was deleted`);
  }
});

test("prune under the limit deletes nothing unless forced", (t) => {
  const target = targetDirectory(t);
  const before = intermediateOutput(target);
  assert.equal(before.length, 8);
  runTargetCommand(prune, target, idle);
  assert.deepEqual(intermediateOutput(target), before);
  runTargetCommand({ ...prune, force: true }, target, idle);
  assert.deepEqual(intermediateOutput(target), []);
});

test("prune refuses while something uses the target directory", (t) => {
  const target = targetDirectory(t);
  const before = intermediateOutput(target);
  assert.throws(
    () => runTargetCommand({ ...prune, force: true }, target, { ...idle, inUse: () => ["pid 7 (Cargo build)"] }),
    /in use by pid 7/,
  );
  assert.deepEqual(intermediateOutput(target), before);
});

test("prune refuses while Cargo holds a build lock, and makes later builds wait", (t) => {
  const target = targetDirectory(t);
  const before = intermediateOutput(target);
  withCargoLocks(target, () => {
    assert.throws(() => runTargetCommand({ ...prune, force: true }, target, idle), /in use by a Cargo build/);
  });
  assert.deepEqual(intermediateOutput(target), before);
  runTargetCommand({ ...prune, force: true }, target, idle);
  assert.deepEqual(intermediateOutput(target), []);
});

test("a program started by relative path from the target directory counts as in use", async (t) => {
  const target = targetDirectory(t);
  // Scoped to the temporary folder, so a build in this repository is not seen.
  const users = () => processesUsing(target, { root: target });
  assert.deepEqual(users(), []);
  const program = path.join(target, "debug", "ticketry");
  // Compiled here because macOS kills relocated copies of its own binaries.
  execFileSync("cc", ["-x", "c", "-o", program, "-"], { input: "#include <unistd.h>\nint main(void) { sleep(60); return 0; }\n" });
  const child = spawn("debug/ticketry", [], { cwd: target, stdio: "ignore" });
  t.after(() => child.kill());
  await once(child, "spawn");
  const found = users();
  // Let an early exit be reported before judging the result.
  await setTimeout(50);
  assert.equal(child.exitCode ?? child.signalCode, null, "the stand-in program exited early");
  assert.deepEqual(found, [`pid ${child.pid} (ticketry)`]);
});

test("Cargo and its tools count as in use only inside this repository", () => {
  const listing = (...processes) => () => ({
    stdout: [[process.pid, "node", "/", "/bin/node"], ...processes]
      .map(([pid, name, cwd, txt]) => `p${pid}\nc${name}\nfcwd\nn${cwd}\nftxt\nn${txt}\nftxt\nn/repo/target/debug/deps/lib.dylib\n`).join(""),
  });
  const users = (...processes) => processesUsing("/repo/target", { root: "/repo", run: listing(...processes) });
  assert.deepEqual(users([7, "cargo", "/repo", "/bin/cargo"], [8, "rustdoc", "/repo/a", "/bin/rustdoc"]), ["pid 7 (cargo)", "pid 8 (rustdoc)"]);
  assert.deepEqual(users([7, "cargo", "/repo-other", "/bin/cargo"], [9, "zsh", "/repo", "/bin/zsh"]), []);
});

test("prune refuses when the process list cannot be read", () => {
  for (const result of [{ stdout: "", status: 1 }, { stdout: "", error: new Error("spawn lsof ENOENT") }]) {
    assert.throws(() => processesUsing("/repo/target", { run: () => result }), /Could not check for running builds/);
  }
});

test("prune does not follow a symlink out of the target directory", (t) => {
  const target = targetDirectory(t);
  const outside = targetDirectory(t);
  symlinkSync(outside, path.join(target, "linked"));
  runTargetCommand({ ...prune, force: true }, target, idle);
  assert.equal(intermediateOutput(outside).length, 8);
});

test("a missing target directory is reported as empty", () => {
  const lines = [];
  runTargetCommand({ command: "size", limitGb: 20 }, "/nonexistent/target", { log: (line) => lines.push(line) });
  assert.match(lines[0], /^0\.0 GB/);
});

test("arguments are validated", () => {
  assert.deepEqual(parseArguments(["prune", "--limit-gb", "5", "--force"]), { command: "prune", limitGb: 5, force: true });
  assert.throws(() => parseArguments([]), /Usage/);
  assert.throws(() => parseArguments(["prune", "--limit-gb"]), /needs a number/);
  assert.throws(() => parseArguments(["prune", "--limit-gb", "-1"]), /needs a number/);
  assert.throws(() => parseArguments(["size", "--force"]), /Unknown option/);
});
