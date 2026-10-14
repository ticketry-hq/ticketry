import { useQuery } from "@apollo/client/react";

import { studioApolloClient } from "../../../../shared/apollo/client";
import { compactWorktrackerId } from "../../../../shared/api/generatedWorktracker";
import { editionHas } from "../../../../shared/config/edition";
import { CurrentWorktreesDocument } from "../generated/currentWorktrees.documents";
import { ModuleVersionControlDocument } from "../generated/moduleVersionControl.documents";
import {
  withCheckoutStatus,
  type WorktreeCheckoutRow,
  type WorktreeCheckoutStatus,
} from "./worktreeCheckoutRows";

export interface WorktreeCheckouts {
  rows: readonly WorktreeCheckoutRow[];
  loading: boolean;
  failed: boolean;
  truncated: boolean;
}

const MAX_ROWS = 100;

/**
 * Every checkout in the module, with live state where it is already known.
 *
 * Identity comes from the cheap cached worktree list so the switcher fills
 * before module files finish loading. Live Git state is read from the module
 * Changes view in the shared cache. The open switcher refreshes that view
 * while retained integrated rows need live Git evidence.
 */
export function useWorktreeCheckouts(moduleId?: string | null, open = false): WorktreeCheckouts {
  const compactModuleId = compactWorktrackerId(moduleId ?? "");
  const showRunWorktrees = editionHas("parallelSubtreeRuns");
  const query = useQuery(CurrentWorktreesDocument, {
    client: studioApolloClient(),
    variables: { moduleId: compactModuleId, editionFilter: showRunWorktrees ? {} : { ephemeral: { eq: false } } },
    skip: !moduleId,
    fetchPolicy: "cache-first",
  });
  const nodes = (query.data ?? query.previousData)?.worktrees.nodes;
  const refreshRetention = open && showRunWorktrees
    && (nodes ?? []).some((node) => node.ephemeral && node.status === "integrated");
  const statusQuery = useQuery(ModuleVersionControlDocument, {
    client: studioApolloClient(),
    variables: { moduleId: compactModuleId },
    skip: !moduleId,
    // External Git edits do not always emit a runtime event. Read only while
    // retained integrated rows are visible, then return to the shared cache.
    fetchPolicy: refreshRetention ? "cache-and-network" : "cache-only",
    pollInterval: refreshRetention ? 2000 : 0,
  });

  const statusByTask = new Map<string, WorktreeCheckoutStatus>();
  for (const status of statusQuery.data?.module_version_control.worktrees ?? []) {
    statusByTask.set(
      status.kind === "module" ? "module" : compactWorktrackerId(status.task_id ?? ""),
      status,
    );
  }

  const visibleNodes = (nodes ?? []).filter((node) => showRunWorktrees || !node.ephemeral);
  const rows: WorktreeCheckoutRow[] = [
    withCheckoutStatus(
      { taskId: null, label: "Module checkout", branch: null },
      statusByTask.get("module"),
    ),
    ...visibleNodes.slice(0, MAX_ROWS).map((node) => withCheckoutStatus(
      {
        taskId: node.taskId,
        label: node.issue
          ? `${node.project?.slug ?? "Work Item"}-${node.issue.sequenceId} ${node.issue.name}`
          : node.branch,
        branch: node.branch,
        run: showRunWorktrees && node.ephemeral,
        integrated: showRunWorktrees && node.ephemeral && node.status === "integrated",
      },
      statusByTask.get(compactWorktrackerId(node.taskId)),
    )),
  ];

  return {
    rows,
    loading: !nodes && !query.error,
    failed: Boolean(query.error),
    truncated: visibleNodes.length > MAX_ROWS,
  };
}
