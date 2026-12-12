import type { BoardModuleRepository } from "./moduleRepository";

export interface ChatMoveTarget {
  readonly macId: string;
  readonly name: string;
  readonly here: boolean;
  readonly availability:
    | { kind: "ready" }
    | { kind: "needs-folder"; repository: BoardModuleRepository }
    | { kind: "unavailable"; reason: string };
}

export interface ChatMoveRequest {
  readonly operationId: string;
  readonly runId: string;
  readonly destinationMacId: string;
}

export type ChatMoveOutcome =
  | { kind: "moved"; destinationRunId: string; destinationMacId: string; sourceRetired?: boolean }
  | { kind: "conflict"; sourceMacName: string; destinationMacName: string }
  | { kind: "refused"; reason: string; codeCopied?: boolean; retrySameOperation?: boolean }
  | { kind: "checkout_blocked"; reason: string }
  | { kind: "pending" };

export interface ChatMoveRuntime {
  subscribe(runId: string, listener: (targets: readonly ChatMoveTarget[]) => void): () => void;
  /** Replaying the same request resumes it through the run authority. */
  move(request: ChatMoveRequest): Promise<ChatMoveOutcome>;
  startConflictResolution?(runId: string, prompt: string): Promise<void>;
}
