/**
 * The duplicate and orphan rules every subtree case checks, during the
 * campaign and at its end. Pure: callers gather the facts through existing
 * product reads, the private tmux inventory and the stubs' records.
 *
 * - `runs`: `{ workItemId, agentRunId, unfinished }` for the root and every
 *   child, from the live run holdings plus each work item's ended runs.
 * - `tmuxSessions`: `parseTmuxAgentSessions(installation.tmuxInventory())`,
 *   read after `runs`; `tmuxSessionsBeforeRuns` is the same read made before
 *   `runs` (defaults to `tmuxSessions`).
 * - `completedRunIds`: runs whose agent wrote its completion record, read
 *   after both inventories. `stoppedRunIds`: runs whose agent emitted `Stop`
 *   (it does so just before completing). `deadAgentRunIds`: started runs
 *   whose agent process was found dead, checked before the completion read.
 *
 * A `duplicate` violation is never transient and fails at once. `count`
 * violations may be a start record not yet written, so callers retry them.
 * An `orphan` fails at once unless the facts prove a reconciliation in
 * flight, which `transition` names:
 *
 * - `launch`: Ticketry commits a run before it creates the run's session,
 *   with the run id labelled atomically, so an unfinished run whose agent has
 *   not started may have no session yet, and a session that appeared after
 *   the run read may name a run that read could not see.
 * - `exit`: the agent stopped or completed, and Ticketry has yet to end its
 *   run or remove its session. A hosted exit ends the run before killing the
 *   session, so an ended run's dead pane is also this. A dead pane for an unfinished run is only this
 *   when the agent completed — the recovery case's downtime exception, where
 *   an agent exits while Ticketry is down and its `remain-on-exit` pane waits
 *   for the next start's reconciliation.
 *
 * Callers bound how long a transition may last; it is never a pass.
 */
export function campaignIntegrityViolations({
  rootId,
  childIds,
  startRecords,
  runs,
  tmuxSessions,
  tmuxSessionsBeforeRuns = tmuxSessions,
  completedRunIds = [],
  stoppedRunIds = [],
  deadAgentRunIds = [],
  final = false,
  liveHelperPids = [],
}) {
  const violations = [];
  const report = (kind, message, transition) => violations.push(transition ? { kind, message, transition } : { kind, message });
  const children = new Set(childIds);

  for (const run of runs.filter((candidate) => candidate.workItemId === rootId)) {
    report("count", `the campaign root has agent run ${run.agentRunId}`);
  }
  for (const record of startRecords.filter((candidate) => !children.has(candidate.work_item_id))) {
    report("count", `start record for ${record.agent_run_id} names ${record.work_item_id}, which is not a campaign child`);
  }
  for (const child of childIds) {
    const starts = startRecords.filter((record) => record.work_item_id === child);
    const childRuns = runs.filter((run) => run.workItemId === child);
    if (starts.length > 1) report("duplicate", `child ${child} has ${starts.length} start records`);
    const unfinished = childRuns.filter((run) => run.unfinished);
    if (unfinished.length > 1) report("duplicate", `child ${child} has ${unfinished.length} unfinished agent runs`);
    if (childRuns.length !== starts.length) {
      report("count", `child ${child} has ${childRuns.length} agent run(s) but ${starts.length} start record(s)`);
    } else if (starts.some((record) => !childRuns.some((run) => run.agentRunId === record.agent_run_id))) {
      report("count", `child ${child}'s start records name runs Ticketry does not hold for it`);
    }
    if (final && starts.length === 0) report("count", `child ${child} has no start record at case end`);
  }

  const unfinishedRuns = runs.filter((run) => run.unfinished);
  if (final) {
    for (const session of tmuxSessions) report("orphan", `private tmux session ${session.session} is still alive at case end`);
    for (const run of unfinishedRuns) report("orphan", `agent run ${run.agentRunId} is unfinished at case end`);
    for (const pid of liveHelperPids) report("orphan", `stub or bridge process ${pid} is still alive at case end`);
    return violations;
  }

  const started = new Set(startRecords.map((record) => record.agent_run_id));
  const completed = new Set(completedRunIds);
  const stopped = new Set([...stoppedRunIds, ...completedRunIds]);
  const dead = new Set(deadAgentRunIds);
  const known = new Set(runs.map((run) => run.agentRunId));
  const isUnfinished = (agentRunId) => unfinishedRuns.some((run) => run.agentRunId === agentRunId);

  // A session in either read existed while the runs were read or just around it.
  const sessions = [...tmuxSessionsBeforeRuns];
  for (const session of tmuxSessions) {
    const index = sessions.findIndex((candidate) => candidate.session === session.session);
    if (index === -1) sessions.push({ ...session, appearedAfterRuns: true });
    else sessions[index] = session;
  }
  for (const session of sessions) {
    if (isUnfinished(session.agentRunId)) continue;
    const label = `private tmux session ${session.session} (run ${session.agentRunId ?? "none"})`;
    if (session.agentRunId && known.has(session.agentRunId) && (session.paneDead || stopped.has(session.agentRunId))) {
      // Ticketry ends a hosted exit's run before it kills the session.
      report("orphan", `${label} outlives its ended run after its agent exited`, "exit");
    } else if (session.appearedAfterRuns && session.agentRunId && !known.has(session.agentRunId) && !started.has(session.agentRunId)) {
      report("orphan", `${label} appeared after the run read, which could not see its run yet`, "launch");
    } else {
      report("orphan", `${label} has no unfinished claimed run`);
    }
  }

  for (const run of unfinishedRuns) {
    const label = `unfinished run ${run.agentRunId} for ${run.workItemId}`;
    const session = sessions.find((candidate) => candidate.agentRunId === run.agentRunId);
    if (!session) {
      if (!started.has(run.agentRunId)) report("orphan", `${label} has no private tmux session yet; its agent has not started`, "launch");
      else if (completed.has(run.agentRunId)) report("orphan", `${label} lost its session after its agent completed; reconciliation must end it`, "exit");
      else report("orphan", `${label} has no live private tmux session`);
    } else if (session.paneDead) {
      if (completed.has(run.agentRunId)) {
        report("orphan", `${label} has a dead pane in ${session.session}; its agent completed and reconciliation must end it`, "exit");
      } else {
        report("orphan", `${label} has a dead pane in ${session.session}, but its agent never completed`);
      }
    } else if (dead.has(run.agentRunId) && !completed.has(run.agentRunId)) {
      report("orphan", `${label} has a live pane, but its agent process is dead and never completed`);
    }
  }

  const childStarts = startRecords.filter((record) => children.has(record.work_item_id)).map((record) => record.agent_run_id);
  for (const agentRunId of childStarts) {
    if (dead.has(agentRunId) || isUnfinished(agentRunId)) continue;
    if (stopped.has(agentRunId)) report("orphan", `agent process for ${agentRunId} outlives its ended run after it stopped`, "exit");
    else report("orphan", `agent process for ${agentRunId} is alive with no unfinished claimed run`);
  }
  return violations;
}

/** `installation.tmuxInventory()` lines as `{ session, agentRunId, paneDead }`. */
export function parseTmuxAgentSessions(inventory) {
  return inventory.split("\n")
    .filter((line) => line && !line.startsWith("<no private tmux"))
    .map((line) => {
      const [session, agentRunId, paneDead] = line.split("|");
      return { session, agentRunId: agentRunId || null, paneDead: paneDead === "1" };
    });
}
