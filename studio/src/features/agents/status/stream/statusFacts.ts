/**
 * Readers for the durable status event families.
 *
 * The outbox stores domain facts, not cache instructions, so every family is
 * narrowed here once and the rest of the consumer works with typed values. An
 * unknown family, a malformed payload, or a payload this build cannot read is
 * `null` — it is skipped rather than guessed at, and the caller leaves its
 * holding untouched.
 */
import type {
  AutomationAttemptPayload,
  RunHoldingPayload,
  RunStatusEventFrame,
} from "../types";
import { toAutomationAttemptRecord, toRunRecord } from "./statusHoldingAdapters";
import { compactWorktrackerId } from "../../../../shared/api/generatedWorktracker";
import type {
  AutomationAttemptRecord,
  RawLifecycleState,
  RunPresentationState,
  RunRecord,
} from "../types";

export const AGENT_RUN_LIFECYCLE = "agent_run.lifecycle";
export const AGENT_RUN_TERMINAL = "agent_run.terminal";
export const AGENT_RUN_TERMINAL_ACTIVITY = "agent_run.terminal_activity";
export const WORK_ITEM_CHANGED = "work_item.changed";
export const WORK_ITEM_DELETED = "work_item.deleted";
export const SPRINT_CHANGED = "sprint.changed";
export const WORKFLOW_STATE_CHANGED = "workflow_state.changed";
export const WORKFLOW_STATE_DELETED = "workflow_state.deleted";
export const DOCUMENT_CHANGED = "document.changed";
export const DOCUMENT_DELETED = "document.deleted";
export const WORKTREE_CHANGED = "worktree.changed";
export const WORKTREE_DELETED = "worktree.deleted";
export const BOARD_PREFERENCES_CHANGED = "board_preferences.changed";
export const ATTACHMENTS_CHANGED = "attachments.changed";

export type BoardPreference = "keybindings" | "instant_launch" | "provider_catalog" | "launch_choices";

const ATTEMPT_KINDS: ReadonlySet<string> = new Set([
  "automation_attempt_created",
  "automation_attempt_outcome",
  "automation_attempt_dismissed",
  "automation_attempt_retried",
  "automation_attempt_delivery",
]);

export interface AgentRunFact {
  readonly family: "agent_run";
  readonly agentRunId: string;
  readonly run: RunRecord | null;
  readonly state: RawLifecycleState;
  readonly effectiveState: RunPresentationState;
  readonly attentionReason: string | null | undefined;
  readonly occurredAt: string;
  readonly exitCode: number | null;
  readonly terminalOutcome: boolean;
}

export interface AgentRunActivityFact {
  readonly family: "agent_run_activity";
  readonly run: RunRecord;
  /** A person renamed this conversation; its title is worth reading again. */
  readonly renamed?: true;
}

export interface WorkItemFact {
  readonly family: "work_item";
  readonly workItemId: string;
  readonly projectId: string | null;
  readonly moduleId: string | null;
  readonly itemKind: "module" | "task" | "unknown";
  readonly historyChanged?: boolean;
  readonly removed: boolean;
  readonly membershipChanged: boolean;
  readonly occurredAt: string | null;
}

export interface WorkflowStateFact {
  readonly family: "workflow_state";
  readonly stateId: string;
  readonly removed: boolean;
  readonly state: WorkflowStateRow | null;
}

export interface SprintFact {
  readonly family: "sprint";
  readonly sprintId: string;
  readonly projectId: string;
}

export interface WorkflowStateRow {
  readonly id: string;
  readonly name: string;
  readonly group: string;
  readonly color: string;
  readonly sort_order: number;
}

export interface AutomationAttemptFact {
  readonly family: "automation_attempt";
  readonly attempt: AutomationAttemptRecord;
  /** A person dismissed the lineage; the snapshot query hides it too. */
  readonly dismissed: boolean;
}

/**
 * One design document appeared, changed, or went away.
 *
 * The fact names the registry it belongs to rather than the query to refetch:
 * `scope` and `ownerId` are exactly the two values the registry cache is keyed
 * by, so a consumer can converge one Work Item's documents or one module's
 * scratch workspace and leave every other registry alone.
 */
export interface DocumentFact {
  readonly family: "document";
  readonly scope: "task" | "scratch";
  readonly ownerId: string;
  readonly moduleId: string | null;
  readonly removed: boolean;
  readonly documentId: string | null;
  readonly relPath: string | null;
  readonly changeKind: string | null;
}

/**
 * One Work Item's Git worktree was created, hit a conflict, was discarded, was
 * integrated, or was finished by a restart.
 *
 * The fact names the *owner* rather than the Work Item whose window asked for
 * the change: one top-level Work Item owns the checkout and its descendants
 * share it, so the owner is the one holding a consumer converges. `projectId`
 * is the project the durable outbox partitioned the fact into, which is what
 * makes a late fact from a project that is no longer selected identifiable.
 */
export interface WorktreeFact {
  readonly family: "worktree";
  readonly topLevelTaskId: string;
  readonly projectId: string;
  readonly removed: boolean;
}

export type StatusFact =
  | AgentRunFact
  | AgentRunActivityFact
  | WorkItemFact
  | SprintFact
  | WorkflowStateFact
  | AutomationAttemptFact
  | DocumentFact
  | WorktreeFact
  | { readonly family: "board_preferences"; readonly keys: readonly BoardPreference[] }
  | { readonly family: "attachments"; readonly workItemId: string }
  | { readonly family: "stage_pipeline"; readonly workItemId: string; readonly projectId: string };

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === "object" && value !== null;

const text = (value: unknown): string | null =>
  typeof value === "string" && value.length > 0 ? value : null;

function readWorkflowStateRow(value: unknown): WorkflowStateRow | null {
  if (!isRecord(value)) return null;
  const id = text(value.id);
  const name = value.name;
  const group = value.group;
  const color = value.color;
  const sortOrder = value.sort_order;
  if (
    id === null ||
    typeof name !== "string" ||
    typeof group !== "string" ||
    typeof color !== "string" ||
    typeof sortOrder !== "number"
  ) {
    return null;
  }
  return { id, name, group, color, sort_order: sortOrder };
}

function readAttempt(value: unknown): AutomationAttemptRecord | null {
  if (!isRecord(value)) return null;
  if (
    text(value.attempt_id) === null ||
    text(value.root_attempt_id) === null ||
    text(value.work_item_id) === null ||
    typeof value.status !== "string" ||
    typeof value.updated_at !== "string"
  ) {
    return null;
  }
  return toAutomationAttemptRecord(value as unknown as AutomationAttemptPayload);
}

function readRun(value: unknown): RunRecord | null {
  if (!isRecord(value)) return null;
  if (
    text(value.agent_run_id) === null ||
    text(value.project_id) === null ||
    text(value.module_id) === null ||
    text(value.scope) === null ||
    text(value.started_at) === null ||
    text(value.state) === null ||
    text(value.effective_state) === null ||
    text(value.updated_at) === null ||
    typeof value.output_sequence !== "number"
  ) {
    return null;
  }
  return toRunRecord(value as unknown as RunHoldingPayload);
}

/** Narrow one durable event into the fact its family describes. */
export function readStatusFact(frame: RunStatusEventFrame): StatusFact | null {
  const payload = frame.payload as Record<string, unknown>;
  switch (frame.event_kind) {
    case ATTACHMENTS_CHANGED: {
      const workItemId = text(frame.work_item_id);
      return frame.payload_version === 1 && workItemId
        ? { family: "attachments", workItemId }
        : null;
    }
    case BOARD_PREFERENCES_CHANGED: {
      if (frame.payload_version !== 1 || !Array.isArray(payload?.keys)) return null;
      const keys = payload.keys.filter((key): key is BoardPreference =>
        key === "keybindings" || key === "instant_launch" || key === "provider_catalog" ||
        key === "launch_choices"
      );
      return keys.length ? { family: "board_preferences", keys } : null;
    }
    case "stage_pipeline_changed": {
      const workItemId = text(frame.work_item_id);
      const projectId = text(frame.project_id);
      return workItemId && projectId ? { family: "stage_pipeline", workItemId, projectId } : null;
    }
    case AGENT_RUN_LIFECYCLE:
    case AGENT_RUN_TERMINAL: {
      const agentRunId = text(payload.agentRunId) ?? text(frame.agent_run_id);
      const state = text(payload.state);
      const occurredAt = text(payload.occurredAt) ?? frame.committed_at;
      if (agentRunId === null || state === null) return null;
      const effectiveState = text(payload.effectiveState) ?? state;
      const attentionReason = typeof payload.attentionReason === "string" ||
        payload.attentionReason === null
        ? payload.attentionReason
        : undefined;
      const exitCode = typeof payload.exitCode === "number" ? payload.exitCode : null;
      const candidate = readRun(payload.run);
      const run = candidate?.agent_run_id === agentRunId &&
          candidate.project_id === frame.project_id
        ? candidate
        : null;
      return {
        family: "agent_run",
        agentRunId,
        run,
        state: state as RawLifecycleState,
        effectiveState: effectiveState as RunPresentationState,
        attentionReason,
        occurredAt,
        exitCode,
        terminalOutcome: frame.event_kind === AGENT_RUN_TERMINAL,
      };
    }
    case AGENT_RUN_TERMINAL_ACTIVITY: {
      const run = readRun(payload.run);
      if (!run) return null;
      return {
        family: "agent_run_activity",
        run,
        ...(payload.type === "renamed" ? { renamed: true as const } : {}),
      };
    }
    case WORK_ITEM_CHANGED:
    case WORK_ITEM_DELETED: {
      const workItemId = text(payload.workItemId) ?? text(frame.work_item_id);
      if (workItemId === null) return null;
      const hasModuleId = Object.prototype.hasOwnProperty.call(payload, "moduleId");
      const moduleId = text(payload.moduleId);
      return {
        family: "work_item",
        workItemId,
        projectId: text(payload.projectId) ?? text(frame.project_id),
        moduleId,
        itemKind: !hasModuleId
          ? "unknown"
          : payload.moduleId === null
            ? "module"
            : moduleId === null
              ? "unknown"
              : "task",
        removed: frame.event_kind === WORK_ITEM_DELETED,
        ...(payload.changeKind === "transitioned" || payload.historyChanged === true
          ? { historyChanged: true }
          : {}),
        // A fact that does not claim a membership change never forces a
        // containing-collection refetch.
        membershipChanged:
          payload.membershipChanged === true ||
          frame.event_kind === WORK_ITEM_DELETED,
        occurredAt: text(payload.occurredAt),
      };
    }
    case WORKFLOW_STATE_CHANGED:
    case WORKFLOW_STATE_DELETED: {
      const stateId = text(payload.stateId) ?? text(frame.subject_id);
      if (stateId === null) return null;
      const removed = frame.event_kind === WORKFLOW_STATE_DELETED;
      const state = removed ? null : readWorkflowStateRow(payload.state);
      // A change with no readable row cannot converge a rename or recolour, so
      // it is skipped rather than applied as a partial state.
      if (!removed && state === null) return null;
      return { family: "workflow_state", stateId, removed, state };
    }
    case SPRINT_CHANGED: {
      const sprintId = text(payload.sprintId);
      const projectId = text(payload.projectId);
      if (!sprintId || !projectId || compactWorktrackerId(projectId) !== compactWorktrackerId(frame.project_id)) return null;
      return { family: "sprint", sprintId, projectId };
    }
    case DOCUMENT_CHANGED:
    case DOCUMENT_DELETED: {
      const ownerId = text(payload.ownerId);
      const scope = payload.scope;
      // Without the bucket there is nothing to converge, and refreshing every
      // registry because one document moved would undo the point of publishing
      // the bucket at all.
      if (ownerId === null || (scope !== "task" && scope !== "scratch")) {
        return null;
      }
      return {
        family: "document",
        scope,
        ownerId,
        moduleId: text(payload.moduleId),
        removed: frame.event_kind === DOCUMENT_DELETED,
        documentId: text(payload.documentId),
        relPath: text(payload.relPath),
        changeKind: text(payload.changeKind),
      };
    }
    case WORKTREE_CHANGED:
    case WORKTREE_DELETED: {
      // The owner is the whole address. A fact that cannot name it describes
      // no holding this consumer can converge, so it is skipped rather than
      // widened into a refresh of every worktree on screen.
      const topLevelTaskId = text(payload.topLevelTaskId);
      if (topLevelTaskId === null) return null;
      return {
        family: "worktree",
        topLevelTaskId,
        projectId: frame.project_id,
        removed: frame.event_kind === WORKTREE_DELETED,
      };
    }
    default: {
      if (!ATTEMPT_KINDS.has(frame.event_kind)) return null;
      const attempt = readAttempt(payload);
      return attempt
        ? {
          family: "automation_attempt",
          attempt,
          dismissed: frame.event_kind === "automation_attempt_dismissed",
        }
        : null;
    }
  }
}
