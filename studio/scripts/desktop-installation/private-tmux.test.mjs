import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import test from "node:test";

import { privateTmux, privateTmuxSocket, resolveTmux } from "./private-tmux.mjs";

const tmux = resolveTmux();

test("diagnostic capture keeps every private session's pane output, labeled by identity", {
  skip: tmux ? false : "tmux is unavailable",
}, async (t) => {
  const tmuxDirectory = mkdtempSync("/private/tmp/ticketry-private-tmux-");
  const server = privateTmux(tmux, tmuxDirectory);
  t.after(() => {
    server.killServer();
    rmSync(tmuxDirectory, { recursive: true, force: true });
  });
  const runTmux = (args) => spawnSync(tmux, ["-L", privateTmuxSocket, ...args], {
    env: { ...process.env, TMUX_TMPDIR: tmuxDirectory },
    encoding: "utf8",
  });
  for (const [session, evidence] of [
    ["first", "first-pane-evidence"],
    ["second", "second-pane-evidence"],
    ["third", "third-pane-evidence"],
  ]) {
    const started = runTmux([
      "new-session", "-d", "-s", session, `printf '${evidence}\\n'; sleep 300`,
    ]);
    assert.equal(started.status, 0, started.stderr);
    runTmux(["set-option", "-t", session, "@pt-agent-run-id", `${session}-run`]);
  }
  const deadline = Date.now() + 5_000;
  let output = server.capture();
  while (!output.includes("third-pane-evidence") && Date.now() < deadline) {
    await new Promise((resolve) => setTimeout(resolve, 50));
    output = server.capture();
  }

  for (const session of ["first", "second", "third"]) {
    assert.match(output, new RegExp(`session=${session} run=${session}-run pane=%\\d+`));
    assert.ok(output.includes(`${session}-pane-evidence`), output);
  }
  assert.ok(
    output.indexOf("session=first") < output.indexOf("first-pane-evidence")
      && output.indexOf("first-pane-evidence") < output.indexOf("session=second"),
    `each pane's output follows its own label:\n${output}`,
  );
});

test("diagnostic capture reports an absent private server instead of reading another tmux", () => {
  const tmuxDirectory = mkdtempSync("/private/tmp/ticketry-private-tmux-");
  try {
    assert.equal(privateTmux(tmux ?? "tmux", tmuxDirectory).capture(), "<no private tmux pane output>\n");
  } finally {
    rmSync(tmuxDirectory, { recursive: true, force: true });
  }
});
