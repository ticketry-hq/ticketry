import assert from "node:assert/strict";
import { execFile, execFileSync, spawnSync } from "node:child_process";
import {
  existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, utimesSync, writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);
const library = fileURLToPath(new URL("process-lock.sh", import.meta.url));

const startOf = (pid) => execFileSync("ps", ["-p", String(pid), "-o", "lstart="], {
  env: { ...process.env, TZ: "UTC0", LC_ALL: "C" }, encoding: "utf8",
}).trim().replace(/\s+/g, " ");
const deadPid = () => spawnSync("/bin/sh", ["-c", "echo $$"], { encoding: "utf8" }).stdout.trim();
const DEAD_OWNER = `${deadPid()} Thu Jan 1 00:00:00 2026`;

function lockDirectory(t) {
  const root = mkdtempSync(path.join(tmpdir(), "ticketry-lock-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const lock = path.join(root, "lock");
  return {
    root, lock,
    /** Leaves a lock behind; without an owner it was never named. */
    leave(directory, { owner, ageSeconds = 0 }) {
      mkdirSync(directory);
      if (owner) writeFileSync(path.join(directory, "owner"), `${owner}\n`);
      const time = Date.now() / 1000 - ageSeconds;
      utimesSync(directory, time, time);
    },
    run(body, timeout = 2) {
      return spawnSync("/bin/sh", ["-c", shell(body, timeout), "sh", lock], { encoding: "utf8" });
    },
  };
}

const shell = (body, timeout) => `set -eu
fail() { echo "$1" >&2; exit 1; }
. '${library}'
LOCK_TIMEOUT_SECONDS=${timeout}
${body}`;

const TAKE = 'acquire_lock "$1"; owns_lock "$1"; echo taken; release_lock "$1"';

function assertTaken({ lock }, result) {
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stdout, /taken/);
  assert.ok(!existsSync(lock) && !existsSync(`${lock}.break`));
}

function assertRefused({ lock }, result) {
  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /timed out waiting/);
  assert.ok(existsSync(lock));
}

test("a lock names its owner by PID and start time, and is removed on release", (t) => {
  const space = lockDirectory(t);
  const result = space.run('acquire_lock "$1"; cat "$1/owner"; process_start $$; release_lock "$1"');
  const [owner, start] = result.stdout.trim().split("\n");
  assert.match(owner, /^\d+ \w{3} \w{3} \d+ [\d:]+ \d{4}$/);
  assert.equal(owner.replace(/^\d+ /, ""), start);
  assert.ok(!existsSync(space.lock));
});

test("a running owner keeps its lock, however old", (t) => {
  const space = lockDirectory(t);
  const owner = `${process.pid} ${startOf(process.pid)}`;
  space.leave(space.lock, { owner, ageSeconds: 86_400 });
  assertRefused(space, space.run(TAKE));
  assert.equal(readFileSync(path.join(space.lock, "owner"), "utf8"), `${owner}\n`);
});

test("a dead owner's lock is taken over", (t) => {
  const space = lockDirectory(t);
  space.leave(space.lock, { owner: DEAD_OWNER });
  assertTaken(space, space.run(TAKE));
});

test("a running process that reused the owner's PID does not keep its lock", (t) => {
  const space = lockDirectory(t);
  space.leave(space.lock, { owner: `${process.pid} Thu Jan 1 00:00:00 2026` });
  assertTaken(space, space.run(TAKE));
});

test("an unnamed lock is left alone until its owner had time to name it", (t) => {
  const space = lockDirectory(t);
  space.leave(space.lock, {});
  assertRefused(space, space.run(TAKE));

  const old = lockDirectory(t);
  old.leave(old.lock, { ageSeconds: 60 });
  assertTaken(old, old.run(TAKE));
});

test("a lock taken since it was judged abandoned is not removed", (t) => {
  const space = lockDirectory(t);
  space.leave(space.lock, { owner: DEAD_OWNER });
  // The second reading of the inode sees another process's new directory.
  const result = space.run(`
lock_inode() { rm -rf "$1"; mkdir "$1"; stat -f %i "$1"; }
if remove_abandoned_lock "$1"; then echo removed; else echo kept; fi`);
  assert.equal(result.stdout, "kept\n", result.stderr);
  assert.ok(existsSync(space.lock));
});

for (const [label, breaker] of [
  ["named", { owner: DEAD_OWNER }],
  ["unnamed", { ageSeconds: 60 }],
]) {
  test(`a process killed while removing an abandoned lock (${label}) does not block others`, (t) => {
    const space = lockDirectory(t);
    space.leave(space.lock, { owner: DEAD_OWNER });
    space.leave(`${space.lock}.break`, breaker);
    assertTaken(space, space.run(TAKE));
  });
}

test("a running process removing an abandoned lock is not interrupted", (t) => {
  const space = lockDirectory(t);
  space.leave(space.lock, { owner: DEAD_OWNER });
  space.leave(`${space.lock}.break`, { owner: `${process.pid} ${startOf(process.pid)}` });
  assertRefused(space, space.run(TAKE));
  assert.ok(existsSync(`${space.lock}.break`));
});

test("processes racing for an abandoned lock hold it one at a time", async (t) => {
  const space = lockDirectory(t);
  space.leave(space.lock, { owner: DEAD_OWNER });
  space.leave(`${space.lock}.break`, { owner: DEAD_OWNER });
  const log = path.join(space.root, "log");
  const body = `acquire_lock "$1"
echo enter >> '${log}'; sleep 0.05; echo leave >> '${log}'
release_lock "$1"`;
  await Promise.all(Array.from({ length: 12 }, () =>
    execFileAsync("/bin/sh", ["-c", shell(body, 60), "sh", space.lock])));
  assert.equal(readFileSync(log, "utf8"), "enter\nleave\n".repeat(12));
});
