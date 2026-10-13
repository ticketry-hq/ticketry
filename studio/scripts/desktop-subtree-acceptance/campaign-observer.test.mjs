import assert from "node:assert/strict";
import test from "node:test";

import { observeCampaign } from "./campaign-observer.mjs";

const root = { id: "root" };
const children = [{ id: "a" }, { id: "b" }];
const start = (child, run, pid) => ({ work_item_id: child, agent_run_id: run, pid, bridge_pid: pid + 1, monotonic_ns: "1" });
const unfinished = (child, run) => ({ workItemId: child, agentRunId: run, unfinished: true });
const ended = (child, run) => ({ workItemId: child, agentRunId: run, unfinished: false });

/**
 * A scripted campaign: each inventory read takes the next line set (the last
 * repeats), and every other fact is whatever the test has set at that moment.
 */
function scriptedCampaign({ inventories, runs = [], starts = [], completed = [], stopped = [], dead = [] }) {
  const facts = { inventories: [...inventories], runs, starts, completed, stopped, dead };
  const records = new Map();
  const observer = observeCampaign({
    installation: {
      tmuxInventory: () => (facts.inventories.length > 1 ? facts.inventories.shift() : facts.inventories[0]),
    },
    stubs: {
      startRecords: () => facts.starts,
      completionRecord: (run) => (facts.completed.includes(run) ? records.get(run) ?? { agent_run_id: run, bridge_pids: [] } : null),
      hooks: (run) => (facts.stopped.includes(run) || facts.completed.includes(run) ? ["SessionStart", "Stop"] : ["SessionStart"]),
    },
    projectId: "project",
    root,
    children,
    readRuns: async () => facts.runs,
    processAlive: (pid) => !facts.dead.includes(pid),
    reconciliationMillis: 400,
  });
  return { observer, facts };
}

const lines = (...entries) => `${entries.join("\n")}\n`;

test("a stray session seen once fails the settle that observed it, even after it disappears", async () => {
  const { observer } = scriptedCampaign({
    inventories: [lines("s-a|run-a|0||node|codex", "stray|unknown-run|0||node|codex"), lines("s-a|run-a|0||node|codex")],
    runs: [unfinished("a", "run-a")],
    starts: [start("a", "run-a", 100)],
  });
  await assert.rejects(observer.settle(300, () => false, "nothing"), /stray .*unknown-run/);
  await assert.rejects(observer.expectConsistent({ timeoutMillis: 300 }), /stray .*unknown-run/);
});

test("a held run whose pane died fails the first sample that sees it", async () => {
  const { observer } = scriptedCampaign({
    inventories: [lines("s-a|run-a|1|0|node|codex")],
    runs: [unfinished("a", "run-a")],
    starts: [start("a", "run-a", 100)],
  });
  await assert.rejects(observer.waitFor(() => true, "anything"), /run-a for a has a dead pane in s-a, but its agent never completed/);
});

test("a held run whose agent process died fails although its pane is live", async () => {
  const { observer } = scriptedCampaign({
    inventories: [lines("s-a|run-a|0||node|codex")],
    runs: [unfinished("a", "run-a")],
    starts: [start("a", "run-a", 100)],
    dead: [100],
  });
  await assert.rejects(observer.sample(), /its agent process is dead and never completed/);
});

test("a launch that gains its session within the reconciliation window passes", async () => {
  const { observer, facts } = scriptedCampaign({
    inventories: [lines("<no private tmux sessions>")],
    runs: [unfinished("a", "run-a")],
  });
  await observer.sample();
  facts.inventories = [lines("s-a|run-a|0||node|codex")];
  facts.starts = [start("a", "run-a", 100)];
  await observer.settle(150, () => false, "nothing");
  assert.equal((await observer.expectConsistent({ timeoutMillis: 300 })).runs.length, 1);
});

test("an explained orphan that outlasts the reconciliation window fails the polling path", async () => {
  const { observer } = scriptedCampaign({
    inventories: [lines("<no private tmux sessions>")],
    runs: [unfinished("a", "run-a")],
  });
  await assert.rejects(observer.waitFor(() => false, "never", { timeoutMillis: 2_000 }),
    /run-a for a has no private tmux session yet.*a launch still unreconciled after \d+ ms/);
});

test("a completed agent's dead pane is the reconciliation the restart owes, and passes once reconciled", async () => {
  const { observer, facts } = scriptedCampaign({
    inventories: [lines("s-a|run-a|1|0|node|codex")],
    runs: [unfinished("a", "run-a")],
    starts: [start("a", "run-a", 100)],
    completed: ["run-a"],
    dead: [100, 101],
  });
  await observer.sample();
  facts.runs = [ended("a", "run-a")];
  await observer.sample();
  facts.inventories = [lines("<no private tmux sessions>")];
  await observer.expectConsistent({ timeoutMillis: 300 });
});
