import type { RunHoldingPayload, RunRecord } from "../../../features/agents/status/types";
import { toRunRecord } from "../../../features/agents/status/stream/statusHoldingAdapters";
import type { PhoneConversationsQuery } from "../generated/phoneConversations.documents";
import { rawId, sampleId } from "./sampleProject";

/** One run on ticket `ticket`, as the status stream sends it. */
export function sampleRun(
  id: string,
  ticket: number,
  change: Partial<Record<keyof RunHoldingPayload | "board_location", unknown>> = {},
): RunHoldingPayload {
  return {
    __typename: "AgentRunHolding",
    agent_run_id: id,
    project_id: sampleId("project", 1),
    task_id: sampleId("ticket", ticket),
    module_id: sampleId("module", 1),
    agent: "claude",
    scope: "task",
    launch_state: null,
    launch_model: null,
    stage_skill_availability: null,
    provider_session_id: null,
    started_at: "2026-08-22T10:00:00Z",
    state: "working",
    effective_state: "working",
    attention_reason: null,
    updated_at: "2026-08-22T10:05:00Z",
    output_sequence: 0,
    last_output_at: null,
    host: "t3_thread",
    workflow_chat: false,
    outside_activity_at: null,
    closed_at: null,
    board_location: null,
    ...change,
  } as unknown as RunHoldingPayload;
}

/** One conversation in module 1, as the status stream sends it. */
export const sampleConversationRun = (
  id: string,
  change: Parameters<typeof sampleRun>[2] = {},
): RunHoldingPayload => sampleRun(id, 1, { task_id: null, scope: "instant", ...change });

type ConversationRow = PhoneConversationsQuery["conversations"][number];

/** The same one, as the Mac's list has it. */
export const sampleConversationRow = (
  id: string,
  change: Partial<ConversationRow> = {},
): ConversationRow => ({
  __typename: "InstantRunTicket",
  agent_run_id: id,
  module_id: rawId("module", 1),
  agent: "claude",
  title: `Title of ${id}`,
  user_title: null,
  started_at: "2026-08-22T10:00:00Z",
  host: "t3_thread",
  ended_at: null,
  end_kind: null,
  outside_activity_at: null,
  closed_at: null,
  ...change,
} as ConversationRow);

export const onAnotherMac = (macName: string) => ({
  mac_id: "mac-2",
  mac_name: macName,
  person_id: null,
  person_name: null,
  source_run_id: "source",
  remote: true,
  last_known: false,
  t3_environment_id: null,
  t3_thread_id: null,
});

/**
 * One conversation in module 1 that runs on another Mac. This is what the Mac
 * makes of what the other one shares (`tests/board_conversation_presence.rs`):
 * a task's scope without a ticket, and neither a name nor a thread to open.
 */
export const sampleConversationElsewhere = (
  source: string,
  macName: string,
  change: Parameters<typeof sampleRun>[2] = {},
): RunHoldingPayload => sampleRun(`board:mac-2:${source}`, 1, {
  task_id: null,
  board_location: { ...onAnotherMac(macName), source_run_id: source },
  ...change,
});

/** The runs as the board holds them. */
export function heldRuns(...runs: RunHoldingPayload[]): Record<string, RunRecord> {
  return Object.fromEntries(runs.map((run) => [run.agent_run_id, toRunRecord(run)]));
}
