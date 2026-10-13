import { setTimeout as delay } from "node:timers/promises";

import { campaignIntegrityViolations, parseTmuxAgentSessions } from "./campaign-integrity.mjs";
import { workItemRuns } from "./persisted-facts.mjs";

// Many acceptance reconciliation passes (the sweep runs every 250 ms).
const RECONCILIATION_MILLIS = 10_000;

/**
 * Watches one campaign for duplicate and orphan agents, reusable by every
 * subtree case. Each `sample()` gathers persisted runs through existing reads,
 * the private tmux inventory, agent process liveness and the stubs' records,
 * ordered so each check reads what can prove it (see `facts`). A duplicate or
 * an unexplained orphan seen in any sample fails the case, then and on every
 * later sample, even if it disappears. An orphan the facts explain as a launch
 * or exit in flight may last at most `reconciliationMillis` from the sample
 * that first saw it. Cases call `sample()` from their own wait loops, so the
 * WebDriver session is never driven concurrently.
 */
export function observeCampaign({
  installation,
  stubs,
  projectId,
  root,
  children,
  readRuns = (workItemIds) => workItemRuns(installation.browser, projectId, workItemIds),
  processAlive = isAlive,
  reconciliationMillis = RECONCILIATION_MILLIS,
}) {
  const childIds = children.map((child) => child.id);
  const failures = [];
  const transitionsSince = new Map();
  const helperPids = new Set();
  const fail = (message) => { if (!failures.includes(message)) failures.push(message); };

  /**
   * The reads are not atomic, so their order is part of the contract: start
   * records before the inventory (a start implies its session existed), the
   * inventory on both sides of the run read (a session in either read
   * existed around it), and completion and `Stop` records after process
   * liveness (an agent records them before it exits).
   */
  async function facts() {
    const startRecords = stubs.startRecords().filter((record) => childIds.includes(record.work_item_id)
      || record.work_item_id === root.id);
    const tmuxSessionsBeforeRuns = parseTmuxAgentSessions(installation.tmuxInventory());
    const runs = await readRuns([root.id, ...childIds]);
    const tmuxSessions = parseTmuxAgentSessions(installation.tmuxInventory());
    const deadAgentRunIds = startRecords.filter((record) => !processAlive(record.pid)).map((record) => record.agent_run_id);
    const completedRunIds = startRecords.filter((record) => stubs.completionRecord(record.agent_run_id))
      .map((record) => record.agent_run_id);
    const stoppedRunIds = startRecords.filter((record) => stubs.hooks(record.agent_run_id).includes("Stop"))
      .map((record) => record.agent_run_id);
    for (const record of stubs.startRecords()) {
      helperPids.add(record.pid);
      helperPids.add(record.bridge_pid);
      for (const pid of stubs.completionRecord(record.agent_run_id)?.bridge_pids ?? []) helperPids.add(pid);
    }
    return {
      rootId: root.id,
      childIds,
      startRecords,
      runs,
      tmuxSessions,
      tmuxSessionsBeforeRuns,
      deadAgentRunIds,
      completedRunIds,
      stoppedRunIds,
    };
  }

  /** Returns the facts and their violations, failing on any duplicate or orphan the contract forbids. */
  async function judgedSample() {
    const current = await facts();
    const violations = campaignIntegrityViolations(current);
    const now = Date.now();
    const inFlight = new Set();
    for (const violation of violations) {
      if (violation.kind === "count") continue;
      if (!violation.transition) {
        fail(`${violation.kind}: ${violation.message}`);
        continue;
      }
      const key = `${violation.transition}: ${violation.message}`;
      inFlight.add(key);
      if (!transitionsSince.has(key)) transitionsSince.set(key, now);
      const lasted = now - transitionsSince.get(key);
      if (lasted > reconciliationMillis) fail(`orphan: ${violation.message} (a ${violation.transition} still unreconciled after ${lasted} ms)`);
    }
    for (const key of transitionsSince.keys()) if (!inFlight.has(key)) transitionsSince.delete(key);
    if (failures.length > 0) throw new Error(`campaign integrity failed: ${failures.join("; ")}`);
    return { current, violations };
  }

  async function sample() {
    return (await judgedSample()).current;
  }

  /**
   * Requires a consistent campaign. A count mismatch can be a start record
   * not yet written and an explained orphan a reconciliation in flight, so
   * both are retried for a bounded time; any other orphan fails at once.
   */
  async function expectConsistent({ final = false, timeoutMillis = 15_000 } = {}) {
    const deadline = Date.now() + timeoutMillis;
    for (;;) {
      const { current, violations: running } = await judgedSample();
      const violations = final
        ? campaignIntegrityViolations({ ...current, final, liveHelperPids: [...helperPids].filter(processAlive) })
        : running;
      if (violations.length === 0) return current;
      if (Date.now() > deadline) {
        throw new Error(`campaign ${final ? "end" : "run"} check failed: ${violations.map((violation) => violation.message).join("; ")}`);
      }
      await delay(250);
    }
  }

  /** Polls `read` until it returns a value, sampling for duplicates and orphans each time. */
  async function waitFor(read, description, { timeoutMillis = 60_000, intervalMillis = 250 } = {}) {
    const deadline = Date.now() + timeoutMillis;
    for (;;) {
      const current = await sample();
      const value = await read(current);
      if (value !== undefined && value !== false) return value;
      if (Date.now() > deadline) throw new Error(`Timed out waiting for ${description}`);
      await delay(intervalMillis);
    }
  }

  /** Samples for `millis`, failing if `forbidden` ever holds or the campaign loses integrity. */
  async function settle(millis, forbidden, description) {
    const deadline = Date.now() + millis;
    while (Date.now() < deadline) {
      const current = await sample();
      const found = await forbidden(current);
      if (found) throw new Error(`${description}: ${typeof found === "string" ? found : JSON.stringify(found)}`);
      await delay(250);
    }
  }

  return { sample, expectConsistent, waitFor, settle, helperPids: () => [...helperPids] };
}

/** Whether a recorded stub or bridge PID is still running. */
export function isAlive(pid) {
  if (!Number.isInteger(pid) || pid <= 0) return false;
  try {
    process.kill(pid, 0);
    return true;
  } catch (error) {
    return error.code === "EPERM";
  }
}
