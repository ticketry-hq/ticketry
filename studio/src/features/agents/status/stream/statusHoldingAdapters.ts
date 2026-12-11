/**
 * Caller-shaped adapters for the published status projections.
 *
 * The generated payloads are the contract; the holding keeps its own record
 * shapes. Converting once, here, keeps the rest of the consumer free of
 * generated types and gives the typed failure detail one place to be narrowed.
 */
import { TERMINAL_RUN_HOST } from "../holdingRunHost";
import type {
  AgentRunScope,
  AutomationAttemptPayload,
  AutomationAttemptRecord,
  BoardRunLocation,
  RawLifecycleState,
  RunHoldingPayload,
  RunRecord,
} from "../types";

type AttemptFailure = AutomationAttemptRecord["failure"];

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === "object" && value !== null;

const string = (value: unknown): string =>
  typeof value === "string" ? value : "";

/**
 * A failure detail is published as JSON, so it is narrowed rather than trusted.
 * A payload without a code is not a usable failure and becomes `null`.
 */
export function toAttemptFailure(value: unknown): AttemptFailure {
  if (!isRecord(value) || typeof value.code !== "string") return null;
  return {
    code: value.code,
    provider: string(value.provider),
    skill: string(value.skill),
    reason: string(value.reason),
    detail: string(value.detail),
    remediation: string(value.remediation),
    retryable: value.retryable === true,
  };
}

export function toAutomationAttemptRecord(
  payload: AutomationAttemptPayload,
): AutomationAttemptRecord {
  return {
    attempt_id: payload.attempt_id,
    root_attempt_id: payload.root_attempt_id,
    retry_of_attempt_id: payload.retry_of_attempt_id,
    work_item_id: payload.work_item_id,
    status: payload.status as AutomationAttemptRecord["status"],
    error: payload.error,
    failure: toAttemptFailure(payload.failure),
    retryable: payload.retryable,
    agent_run_id: payload.agent_run_id,
    delivery_mode: payload.delivery_mode as AutomationAttemptRecord["delivery_mode"],
    updated_at: payload.updated_at,
  };
}

function boardLocation(value: unknown): BoardRunLocation | null {
  if (!isRecord(value) || typeof value.mac_id !== "string" ||
      typeof value.mac_name !== "string" || typeof value.source_run_id !== "string" ||
      typeof value.remote !== "boolean" || typeof value.last_known !== "boolean") return null;

  const optional = (value: unknown) => typeof value === "string" ? value : null;
  return {
    mac_id: value.mac_id,
    mac_name: value.mac_name,
    source_run_id: value.source_run_id,
    remote: value.remote,
    last_known: value.last_known,
    person_id: optional(value.person_id),
    person_name: optional(value.person_name),
    t3_environment_id: optional(value.t3_environment_id),
    t3_thread_id: optional(value.t3_thread_id),
  };
}

export function toRunRecord(payload: RunHoldingPayload): RunRecord {
  // The field is optional while older status publishers are still in flight.
  const attentionReason = (
    payload as RunHoldingPayload & { attention_reason?: string | null }
  ).attention_reason ?? null;
  return {
    agent_run_id: payload.agent_run_id,
    project_id: payload.project_id,
    task_id: payload.task_id,
    module_id: payload.module_id,
    agent: payload.agent,
    scope: payload.scope as AgentRunScope,
    launch_state: payload.launch_state,
    launch_model: payload.launch_model,
    stage_skill_availability: payload.stage_skill_availability ?? null,
    provider_session_id: payload.provider_session_id,
    started_at: payload.started_at,
    state: payload.state as RawLifecycleState,
    effective_state: payload.effective_state as RunRecord["effective_state"],
    attention_reason: attentionReason,
    updated_at: payload.updated_at,
    output_sequence: payload.output_sequence,
    last_output_at: payload.last_output_at,
    host: payload.host ?? TERMINAL_RUN_HOST,
    workflow_chat: payload.workflow_chat ?? false,
    outside_activity_at: payload.outside_activity_at ?? null,
    closed_at: payload.closed_at ?? null,
    board_location: boardLocation((payload as { board_location?: unknown }).board_location),
  };
}
