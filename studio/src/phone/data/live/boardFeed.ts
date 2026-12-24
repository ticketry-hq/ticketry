import {
  replaceAgentStatusSnapshot,
  switchAgentStatusProject,
} from "../../../features/agents/status/apolloHolding";
import { writeRunFact } from "../../../features/agents/status/stream/runFactHolding";
import { readStatusFact } from "../../../features/agents/status/stream/statusFacts";
import {
  toAutomationAttemptRecord,
  toRunRecord,
} from "../../../features/agents/status/stream/statusHoldingAdapters";
import type {
  RunStatusEventFrame,
  RunStatusSnapshotFrame,
} from "../../../features/agents/status/types";
import { publicWorktrackerId } from "../../../shared/api/generatedWorktracker";
import { createReload } from "./reload";

export interface BoardFeedOptions {
  loadTickets(projectId: string): Promise<void>;
  /** States, types, modules, folders and agents. */
  loadCatalog(projectId: string): Promise<void>;
  /** One ticket changed; its open screen reads it again. */
  onTicketChanged(ticketId: string): void;
  /** One agent did something; its open chat reads on at once. */
  onRunChanged(runId: string): void;
}

/** What the live stream does to the board it follows. */
export interface BoardFeed {
  follow(projectId: string): void;
  snapshot(frame: RunStatusSnapshotFrame): void;
  /** False when the fact is about a run no snapshot has shown yet. */
  apply(frame: RunStatusEventFrame): boolean;
  /**
   * The stream has replayed everything it held. Resolves once the board is as
   * new as the stream; rejects when a phone that has read nothing yet cannot.
   */
  caughtUp(): Promise<void>;
  /** Read the tickets again, after a write whose answer cannot place them. */
  reloadTickets(): Promise<void>;
  /** Read the whole board again. Rejects when any of it fails. */
  reloadAll(): Promise<void>;
  cancel(): void;
}

export function createBoardFeed(options: BoardFeedOptions): BoardFeed {
  let project = "";
  let loaded = false;
  const tickets = createReload(() => options.loadTickets(project));
  const catalog = createReload(() => options.loadCatalog(project));

  const reloadAll = async () => {
    await Promise.all([tickets.now(), catalog.now()]);
    loaded = true;
  };

  return {
    follow(projectId) {
      project = projectId;
      switchAgentStatusProject(projectId);
    },
    snapshot(frame) {
      replaceAgentStatusSnapshot(
        frame.project_id,
        frame.runs.map(toRunRecord),
        frame.automation_attempts.map(toAutomationAttemptRecord),
      );
    },
    apply(frame) {
      const fact = readStatusFact(frame);
      const written = writeRunFact(fact);
      if (fact?.family === "agent_run") options.onRunChanged(fact.agentRunId);
      if (written !== "not_run_fact") return written === "applied";
      if (fact?.family === "work_item") {
        if (fact.itemKind !== "module") {
          tickets.request();
          options.onTicketChanged(publicWorktrackerId(fact.workItemId));
        }
        if (fact.itemKind !== "task") catalog.request();
      } else if (fact?.family === "workflow_state") {
        catalog.request();
      } else if (fact?.family === "board_preferences" && fact.keys.includes("provider_catalog")) {
        catalog.request();
      }
      return true;
    },
    async caughtUp() {
      // The first load waits for the stream, so nothing can change between
      // the rows and the facts that follow them.
      if (!loaded) return reloadAll();
      tickets.settleDebt();
      // Folders, module order and agent settings change without a fact.
      catalog.request();
    },
    reloadTickets: () => tickets.now(),
    reloadAll,
    cancel() {
      tickets.cancel();
      catalog.cancel();
    },
  };
}
