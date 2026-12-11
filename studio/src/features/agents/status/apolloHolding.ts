import { gql } from "@apollo/client";
import { cachedRunHost, recordRunHost } from "./holdingRunHost";

import { studioApolloClient } from "../../../shared/apollo/client";
import { stageSkillObservationGeneration } from "../../../shared/apollo/agentRunStageSkillGuardLink";
import { compactWorktrackerId } from "../../../shared/api/generatedWorktracker";
import {
  isAwaitingUser,
  isTerminalOutcome,
  stallDeadlineAt,
} from "./runPresentation";
import type {
  AgentStatusData,
  AutomationAttemptRecord,
  RunRecord,
} from "./types";

const ActiveProjectRunStatusDocument = gql`
  query ActiveProjectRunStatus {
    activeProjectRunStatus @client {
      __typename
      projectId
      stallEpoch
      complete @client
      runs {
        __typename
        id
        projectId @client
        taskId @client
        moduleId @client
        agent
        scope
        launchState
        launchModel
        stageSkillAvailability
        stageSkillObservationGeneration @client
        providerSessionId
        attentionReason @client
        startedAt
        state @client
        effectiveState @client
        updatedAt @client
        exitCode
        outputSequence @client
        lastOutputAt @client
        host
        workflowChat
        outsideActivityAt @client
        closedAt @client
        boardLocation @client
      }
      automationAttempts {
        __typename
        rootAttemptId
        attemptId
        retryOfAttemptId
        workItemId
        status
        error
        failure
        retryable
        agentRunId
        deliveryMode
        updatedAt
      }
    }
  }
`;

const AgentRunStatusFragment = gql`
  fragment AgentRunStatusFields on AgentRuns {
    __typename
    id
    projectId @client
    taskId @client
    moduleId @client
    agent
    scope
    launchState
    launchModel
    stageSkillAvailability
    stageSkillObservationGeneration @client
    providerSessionId
    attentionReason @client
    startedAt
    state @client
    effectiveState @client
    updatedAt @client
    exitCode
    outputSequence @client
    lastOutputAt @client
    host
    workflowChat
    outsideActivityAt @client
    closedAt @client
    boardLocation @client
  }
`;

interface CachedRun {
  __typename: "AgentRuns";
  id: string;
  projectId: string | null;
  taskId: string | null;
  moduleId: string;
  agent: string | null;
  scope: string;
  launchState: string | null;
  launchModel: string | null;
  stageSkillAvailability: string | null;
  stageSkillObservationGeneration: number;
  providerSessionId: string | null;
  attentionReason: string | null;
  startedAt: string | null;
  state: string;
  effectiveState: string | null;
  updatedAt: string;
  exitCode: number | null;
  outputSequence: number;
  lastOutputAt: string | null;
  host: string;
  workflowChat: boolean;
  outsideActivityAt: string | null;
  closedAt: string | null;
  boardLocation: RunRecord["board_location"];
}

interface CachedAttempt {
  __typename: "AutomationAttemptStatus";
  rootAttemptId: string;
  attemptId: string;
  retryOfAttemptId: string | null;
  workItemId: string;
  status: string;
  error: string | null;
  failure: AutomationAttemptRecord["failure"];
  retryable: boolean;
  agentRunId: string | null;
  deliveryMode: AutomationAttemptRecord["delivery_mode"];
  updatedAt: string;
}

interface CachedHolding {
  complete: boolean;
  __typename: "ProjectRunStatus";
  projectId: string;
  stallEpoch: number;
  runs: CachedRun[];
  automationAttempts: CachedAttempt[];
}

interface HoldingQueryData {
  activeProjectRunStatus: CachedHolding | null;
}

const EMPTY_HOLDING: AgentStatusData = {
  projectId: null,
  complete: false,
  runs: {},
  automationAttempts: {},
  automationByTask: {},
  stallEpoch: 0,
};

let lastCachedHolding: CachedHolding | null = null;
let lastHolding: AgentStatusData = EMPTY_HOLDING;

function cacheRun(run: RunRecord, observeStageSkills = true): CachedRun {
  return {
    __typename: "AgentRuns",
    id: compactWorktrackerId(run.agent_run_id),
    projectId: run.project_id ?? null,
    taskId: run.task_id,
    moduleId: run.module_id,
    agent: run.agent ?? null,
    scope: run.scope,
    launchState: run.launch_state ?? null,
    launchModel: run.launch_model ?? null,
    stageSkillAvailability: run.stage_skill_availability ?? null,
    stageSkillObservationGeneration: stageSkillObservationGeneration(studioApolloClient().cache, run.agent_run_id)
      + (observeStageSkills ? 1 : 0),
    providerSessionId: run.provider_session_id ?? null,
    attentionReason: run.attention_reason ?? null,
    startedAt: run.started_at ?? null,
    state: run.state,
    effectiveState: run.effective_state ?? null,
    updatedAt: run.updated_at,
    exitCode: run.exit_code ?? null,
    outputSequence: run.output_sequence ?? 0,
    lastOutputAt: run.last_output_at ?? null,
    ...cachedRunHost(run),
    boardLocation: run.board_location ?? null,
  };
}

function runRecord(run: CachedRun): RunRecord {
  return {
    agent_run_id: compactWorktrackerId(run.id),
    project_id: run.projectId ?? undefined,
    task_id: run.taskId,
    module_id: run.moduleId,
    agent: run.agent,
    scope: run.scope as RunRecord["scope"],
    launch_state: run.launchState,
    launch_model: run.launchModel,
    stage_skill_availability: run.stageSkillAvailability,
    provider_session_id: run.providerSessionId,
    attention_reason: run.attentionReason,
    started_at: run.startedAt ?? undefined,
    state: run.state as RunRecord["state"],
    effective_state: run.effectiveState as RunRecord["effective_state"],
    updated_at: run.updatedAt,
    exit_code: run.exitCode,
    output_sequence: run.outputSequence,
    last_output_at: run.lastOutputAt,
    ...recordRunHost(run),
    board_location: run.boardLocation ?? null,
  };
}

function cacheAttempt(attempt: AutomationAttemptRecord): CachedAttempt {
  return {
    __typename: "AutomationAttemptStatus",
    rootAttemptId: attempt.root_attempt_id,
    attemptId: attempt.attempt_id,
    retryOfAttemptId: attempt.retry_of_attempt_id,
    workItemId: attempt.work_item_id,
    status: attempt.status,
    error: attempt.error,
    failure: attempt.failure,
    retryable: attempt.retryable,
    agentRunId: attempt.agent_run_id,
    // An attempt from a build that predates the delivery column carries no
    // mode at all. The cache rejects a write with a field missing — and a
    // rejected write loses the whole holding, not just the mode — so absent
    // is normalised to "not delivered" here.
    deliveryMode: attempt.delivery_mode ?? null,
    updatedAt: attempt.updated_at,
  };
}

function attemptRecord(attempt: CachedAttempt): AutomationAttemptRecord {
  return {
    attempt_id: attempt.attemptId,
    root_attempt_id: attempt.rootAttemptId,
    retry_of_attempt_id: attempt.retryOfAttemptId,
    work_item_id: attempt.workItemId,
    status: attempt.status as AutomationAttemptRecord["status"],
    error: attempt.error,
    failure: attempt.failure,
    retryable: attempt.retryable,
    agent_run_id: attempt.agentRunId,
    delivery_mode: attempt.deliveryMode as AutomationAttemptRecord["delivery_mode"],
    updated_at: attempt.updatedAt,
  };
}

function writeHolding(holding: CachedHolding): void {
  const client = studioApolloClient();
  client.cache.writeQuery<HoldingQueryData>({
    query: ActiveProjectRunStatusDocument,
    data: { activeProjectRunStatus: holding },
  });
  client.cache.gc();
}

function writeRun(run: RunRecord, observeStageSkills = false): void {
  const client = studioApolloClient();
  client.cache.writeFragment<CachedRun>({
    id: client.cache.identify({ __typename: "AgentRuns", id: run.agent_run_id }),
    fragment: AgentRunStatusFragment,
    data: cacheRun(run, observeStageSkills),
  });
}

function readCachedHolding(): CachedHolding | null {
  return studioApolloClient().cache.readQuery<HoldingQueryData>({
    query: ActiveProjectRunStatusDocument,
  })?.activeProjectRunStatus ?? null;
}

export function readAgentStatusHolding(): AgentStatusData {
  const holding = readCachedHolding();
  if (!holding) return EMPTY_HOLDING;
  if (holding === lastCachedHolding) return lastHolding;
  const runs = Object.fromEntries(
    holding.runs.map((run) => {
      const record = runRecord(run);
      return [record.agent_run_id, record];
    }),
  );
  const attempts = holding.automationAttempts.map(attemptRecord);
  lastCachedHolding = holding;
  lastHolding = {
    projectId: holding.projectId,
    complete: holding.complete,
    runs,
    automationAttempts: Object.fromEntries(
      attempts.map((attempt) => [attempt.root_attempt_id, attempt]),
    ),
    automationByTask: attempts.reduce<Record<string, string[]>>(
      (byTask, attempt) => {
        const roots = byTask[attempt.work_item_id] ?? [];
        if (!roots.includes(attempt.root_attempt_id)) {
          byTask[attempt.work_item_id] = [...roots, attempt.root_attempt_id];
        }
        return byTask;
      },
      {},
    ),
    stallEpoch: holding.stallEpoch,
  };
  return lastHolding;
}

/**
 * One run by id, from wherever Apollo holds it: the live projection first, then
 * the shared `AgentRuns:{id}` entity a WorkItem restore retained. Ended runs
 * reach the client only through the WorkItem read and never join the live
 * projection, so anything that reopens a run resolves it here rather than off
 * `readAgentStatusHolding().runs`.
 */
export function readAgentRun(runId: string): RunRecord | null {
  const held = readAgentStatusHolding().runs[compactWorktrackerId(runId)];
  if (held) return held;
  const client = studioApolloClient();
  const cached = client.cache.readFragment<CachedRun>({
    id: client.cache.identify({ __typename: "AgentRuns", id: runId }),
    fragment: AgentRunStatusFragment,
  });
  return cached ? runRecord(cached) : null;
}

/**
 * Retain a run restored from a WorkItem read on its shared cache entity, so it
 * can be reopened without joining the live projection — `runs` stays the live
 * set. The projection wins wherever it already holds the run: its row is the
 * fresher one, and it reads through this very entity, so stamping an ended read
 * row over it would rewrite the projection itself.
 */
export function retainRestoredAgentRun(run: RunRecord): void {
  if (readAgentStatusHolding().runs[run.agent_run_id]) return;
  writeRun(run);
}

export function subscribeAgentStatusHolding(onChange: () => void): () => void {
  return studioApolloClient().cache.watch({
    query: ActiveProjectRunStatusDocument,
    optimistic: true,
    callback: onChange,
  });
}

export function switchAgentStatusProject(projectId: string): void {
  if (readCachedHolding()?.projectId === projectId) return;
  writeHolding({
    __typename: "ProjectRunStatus",
    projectId,
    complete: false,
    stallEpoch: 0,
    runs: [],
    automationAttempts: [],
  });
}

export function replaceAgentStatusSnapshot(
  projectId: string,
  runs: readonly RunRecord[],
  attempts: readonly AutomationAttemptRecord[],
): boolean {
  const current = readCachedHolding();
  if (!current || current.projectId !== projectId) return false;
  writeHolding({
    __typename: "ProjectRunStatus",
    projectId,
    complete: true,
    stallEpoch: current.stallEpoch,
    runs: runs.map((run) => cacheRun(run)),
    automationAttempts: attempts.map(cacheAttempt),
  });
  return true;
}

function stateSupersedes(
  current: RunRecord,
  state: RunRecord["state"],
  at: string,
): boolean {
  const comparison = Date.parse(at) - Date.parse(current.updated_at);
  if (comparison !== 0) return comparison > 0;
  return isTerminalOutcome(state) && !isTerminalOutcome(current.state);
}

function incomingRunSupersedes(
  current: RunRecord,
  incoming: RunRecord,
): boolean {
  const comparison = Date.parse(incoming.updated_at) - Date.parse(current.updated_at);
  if (comparison !== 0) return comparison > 0;
  return isTerminalOutcome(incoming.state) && !isTerminalOutcome(current.state);
}

export function applyAgentRunState(
  runId: string,
  state: RunRecord["state"],
  at: string,
  exitCode?: number | null,
  effectiveState?: RunRecord["effective_state"],
  attentionReason?: string | null,
): boolean {
  const run = readAgentStatusHolding().runs[runId];
  if (!run) return false;
  if (!stateSupersedes(run, state, at)) return true;
  writeRun({
    ...run,
    state,
    effective_state: effectiveState ?? state,
    attention_reason: state === "needs_input"
      ? attentionReason === undefined ? run.attention_reason ?? null : attentionReason
      : null,
    updated_at: at,
    exit_code: exitCode ?? run.exit_code ?? null,
  });
  return true;
}

export function applyAgentRunActivity(incoming: RunRecord): boolean {
  const current = readAgentStatusHolding().runs[incoming.agent_run_id];
  if (!current) return false;
  if (isTerminalOutcome(current.state)) return true;
  if ((incoming.output_sequence ?? 0) <= (current.output_sequence ?? 0)) {
    return true;
  }
  writeRun({
    ...current,
    effective_state: incoming.effective_state,
    output_sequence: incoming.output_sequence,
    last_output_at: incoming.last_output_at,
  });
  return true;
}

/**
 * Writes a chat run's host facts (outside activity, closed) onto the held
 * run, whatever its state: a close the page just committed, or the watcher's
 * mark, which also undoes a close. Ended chat runs keep both facts current.
 */
export function writeAgentRunHostFacts(
  runId: string,
  facts: Partial<Pick<RunRecord, "outside_activity_at" | "closed_at">>,
): boolean {
  const current = readAgentStatusHolding().runs[compactWorktrackerId(runId)];
  if (!current) return false;
  writeRun({ ...current, ...facts });
  return true;
}

export function upsertAgentRun(incoming: RunRecord): void {
  const current = readCachedHolding();
  if (!current) {
    const projectId = incoming.project_id ?? "";
    switchAgentStatusProject(projectId);
    replaceAgentStatusSnapshot(projectId, [incoming], []);
    return;
  }
  const held = readAgentStatusHolding().runs[incoming.agent_run_id];
  if (held && !incomingRunSupersedes(held, incoming)) {
    const location = incoming.board_location;
    // Connectivity can change without the owning Mac recording a run tick.
    if (location && incoming.updated_at === held.updated_at &&
        (held.board_location?.last_known !== location.last_known ||
         held.board_location?.mac_name !== location.mac_name ||
         held.board_location?.person_name !== location.person_name ||
         held.board_location?.t3_environment_id !== location.t3_environment_id ||
         held.board_location?.t3_thread_id !== location.t3_thread_id ||
         held.closed_at !== incoming.closed_at)) {
      writeRun({ ...held, board_location: location, closed_at: incoming.closed_at });
    }
    if (
      !isTerminalOutcome(held.state) &&
      (incoming.output_sequence ?? 0) > (held.output_sequence ?? 0)
    ) {
      applyAgentRunActivity(incoming);
    }
    return;
  }
  const merged = held && (incoming.output_sequence ?? 0) < (held.output_sequence ?? 0)
    ? {
        ...incoming,
        effective_state: incoming.state,
        output_sequence: held.output_sequence,
        last_output_at: held.last_output_at,
      }
    : incoming;
  if (held) {
    writeRun(merged, true);
    return;
  }
  writeHolding({
    ...current,
    runs: [...current.runs, cacheRun(merged)],
  });
}

export function upsertAutomationAttempt(
  attempt: AutomationAttemptRecord,
): void {
  const current = readCachedHolding();
  if (!current) return;
  const remaining = current.automationAttempts.filter(
    (held) => held.rootAttemptId !== attempt.root_attempt_id,
  );
  writeHolding({
    ...current,
    automationAttempts: [...remaining, cacheAttempt(attempt)],
  });
}

/**
 * Drops a lineage a person dismissed: its root no longer shows anywhere. Only
 * while the dismissed attempt is still the lineage's newest: a retry already
 * held (Rust leaves its source 'failed', so the source can still be
 * dismissed) keeps showing its own pending or failed state.
 */
export function dropAutomationAttempt(rootAttemptId: string, attemptId: string): void {
  const current = readCachedHolding();
  if (!current) return;
  const remaining = current.automationAttempts.filter(
    (held) => held.rootAttemptId !== rootAttemptId || held.attemptId !== attemptId,
  );
  if (remaining.length === current.automationAttempts.length) return;
  writeHolding({ ...current, automationAttempts: remaining });
}

/** Whether `attemptId` is still its lineage's newest held attempt (no retry since). */
export function isNewestAutomationAttempt(attemptId: string): boolean {
  return readCachedHolding()?.automationAttempts.some((held) => held.attemptId === attemptId)
    ?? false;
}

export function markStalledAgentRuns(now: number = Date.now()): void {
  for (const run of Object.values(readAgentStatusHolding().runs)) {
    if (isTerminalOutcome(run.state) || isAwaitingUser(run.state)) continue;
    const deadline = stallDeadlineAt(run);
    if (deadline === null || deadline > now || run.effective_state === "stalled") {
      continue;
    }
    writeRun({ ...run, effective_state: "stalled" });
  }
}

export function replaceAgentStatusHolding(data: AgentStatusData): void {
  const client = studioApolloClient();
  if (data.projectId === null) {
    client.cache.writeQuery<HoldingQueryData>({
      query: ActiveProjectRunStatusDocument,
      data: { activeProjectRunStatus: null },
    });
    client.cache.gc();
    return;
  }
  writeHolding({
    __typename: "ProjectRunStatus",
    projectId: data.projectId,
    complete: data.complete ?? true,
    stallEpoch: data.stallEpoch,
    runs: Object.values(data.runs).map((run) => cacheRun(run)),
    automationAttempts: Object.values(data.automationAttempts).map(cacheAttempt),
  });
}

export function advanceAgentStatusStallEpoch(): void {
  const current = readCachedHolding();
  if (!current) return;
  writeHolding({ ...current, stallEpoch: current.stallEpoch + 1 });
}

export function pruneAgentRuns(olderThan: string): void {
  const current = readAgentStatusHolding();
  if (!current.projectId) return;
  const cutoff = Date.parse(olderThan);
  replaceAgentStatusHolding({
    ...current,
    runs: Object.fromEntries(Object.entries(current.runs).filter(([, run]) =>
      !isTerminalOutcome(run.state) || Date.parse(run.updated_at) >= cutoff
    )),
  });
}
