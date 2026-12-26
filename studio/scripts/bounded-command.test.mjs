import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";

import { allFinished, runCommand } from "./bounded-command.mjs";

const node = (source, options) => runCommand(process.execPath, ["-e", source], options);

test("a command resolves with its output and rejects with everything it printed", async () => {
  assert.equal(await node("process.stdout.write('done')"), "done");
  await assert.rejects(
    node("console.log('to stdout'); console.error('to stderr'); process.exit(3)"),
    (error) => /failed \(3\)/.test(error.message)
      && /to stdout/.test(error.message) && /to stderr/.test(error.message),
  );
  await assert.rejects(runCommand("ticketry-no-such-command", []), /could not start/);
});

test("more commands than slots all run, and failures free their slot", async () => {
  const commands = Array.from({ length: 20 }, (_, index) =>
    node(index % 2 ? "process.exit(1)" : `process.stdout.write('${index}')`));
  const results = await Promise.allSettled(commands);
  assert.equal(results.filter(({ status }) => status === "fulfilled").length, 10);
  assert.equal(await node("process.stdout.write('free')"), "free");
});

test("a failure is reported only after the other commands have finished", async () => {
  const directory = mkdtempSync(path.join(tmpdir(), "ticketry-bounded-command-"));
  const file = path.join(directory, "slow");
  try {
    await assert.rejects(allFinished([
      node("process.exit(1)"),
      node(`setTimeout(() => require("node:fs").writeFileSync(${JSON.stringify(file)}, "written"), 300)`),
    ]), /failed \(1\)/);
    assert.equal(readFileSync(file, "utf8"), "written");
  } finally {
    rmSync(directory, { recursive: true, force: true });
  }
});
