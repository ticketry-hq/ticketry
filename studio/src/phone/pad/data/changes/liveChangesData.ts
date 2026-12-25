import type { OperationVariables } from "@apollo/client";
import type { TypedDocumentNode } from "@graphql-typed-document-node/core";

import {
  CurrentWorktreesDocument,
  type CurrentWorktreesQuery,
} from "../../../../features/agents/worktrees/generated/currentWorktrees.documents";
import { ModuleFileDiffDocument, type ModuleFileDiffQuery } from "../../../../features/agents/worktrees/generated/moduleFileDiff.documents";
import { WorktreeChangesDocument, type WorktreeChangesQuery } from "../../../../features/agents/worktrees/generated/worktreeChanges.documents";
import { WorktreeFileDiffDocument, type WorktreeFileDiffQuery } from "../../../../features/agents/worktrees/generated/worktreeFileDiff.documents";
import { WorktreeMergePreviewDocument, type WorktreeMergePreviewQuery } from "../../../../features/agents/worktrees/generated/worktreeMergePreview.documents";
import { WorktreeMergeRecoveryDocument, type WorktreeMergeRecoveryQuery } from "../../../../features/agents/worktrees/generated/worktreeMergeRecovery.documents";
import { WorktreeStatusDocument, type WorktreeStatusQuery } from "../../../../features/agents/worktrees/generated/worktreeStatus.documents";
import { compactWorktrackerId, publicWorktrackerId } from "../../../../shared/api/generatedWorktracker";
import { createChangeSignal } from "../../../data/live/changeSignal";
import type { LivePadOptions } from "../livePadData";
import { checkoutKey, type ChangesData, type Checkout, type CheckoutRef, type Fresh } from "./changesData";
import { conflictOf, mergePreviewOf, moduleChanges, taskChanges, worktreeOf } from "./checkoutFacts";
import { PhoneModuleCheckoutDocument, type PhoneModuleCheckoutQuery } from "./generated/phoneModuleCheckout.documents";
import { checkGitAction, rememberGitFacts } from "./gitFacts";
import { createGitWork } from "./gitWork";
import { performGitAction } from "./performGitAction";
import { useFreshRead } from "./useFreshRead";

const checkoutsOf = ({ worktrees }: CurrentWorktreesQuery): Checkout[] =>
  worktrees.nodes.map(({ taskId, branch, issue, project }) => ({
    ticketId: publicWorktrackerId(taskId),
    name: issue ? `${project?.slug ?? "Ticket"}-${issue.sequenceId} ${issue.name}` : branch,
    branch,
  }));

const changesOfTask = (data: WorktreeChangesQuery) => taskChanges(data.worktree_changes);
const changesOfModule = (data: PhoneModuleCheckoutQuery) => moduleChanges(data.module_version_control.checkout);
const worktree = (data: WorktreeStatusQuery) => worktreeOf(data.worktree_status);
const diffOfTask = (data: WorktreeFileDiffQuery) => data.worktree_file_diff;
const diffOfModule = (data: ModuleFileDiffQuery) => data.module_file_diff;
const mergePreview = (data: WorktreeMergePreviewQuery) => mergePreviewOf(data.worktree_merge_preview);
const conflict = (data: WorktreeMergeRecoveryQuery) => conflictOf(data.worktree_merge_recovery);

/** Worktrees of the Mac's own parallel runs come and go with them. */
const TICKETS_ONLY = { ephemeral: { eq: false } };

export function liveChangesData({ link }: LivePadOptions): ChangesData {
  /** Told when something was done to a checkout from here. */
  const acted = createChangeSignal();
  const git = createGitWork({
    perform: (request, operationId) => performGitAction(link, request, operationId),
    remember: rememberGitFacts,
    check: checkGitAction,
    onChanged: () => acted.emitAll(),
  });

  /** The two kinds of checkout answer to different operations with the same content. */
  function useCheckoutRead<Task, Module, T>(checkout: CheckoutRef, stamp: string, options: {
    task: readonly [TypedDocumentNode<Task, never>, (data: Task) => T];
    module: readonly [TypedDocumentNode<Module, never>, (data: Module) => T];
    more?: Record<string, string>;
  }): Fresh<T> {
    const { moduleId, ticketId } = checkout;
    const [document, adapt] = ticketId === null ? options.module : options.task;
    return useFreshRead({
      document: document as TypedDocumentNode<Task | Module, OperationVariables>,
      adapt: adapt as (data: Task | Module) => T,
      variables: {
        ...(ticketId === null
          ? { moduleId: compactWorktrackerId(moduleId) }
          : { taskId: compactWorktrackerId(ticketId) }),
        ...options.more,
      },
      signal: acted, topic: checkoutKey(checkout), stamp,
    });
  }

  return {
    git,
    refresh: () => acted.emitAll(),
    useCheckouts: (moduleId) => useFreshRead({
      document: CurrentWorktreesDocument,
      variables: { moduleId: compactWorktrackerId(moduleId), editionFilter: TICKETS_ONLY },
      signal: acted, topic: moduleId, stamp: "", adapt: checkoutsOf,
    }),
    useChanges: (checkout, stamp) => useCheckoutRead(checkout, stamp, {
      task: [WorktreeChangesDocument, changesOfTask],
      module: [PhoneModuleCheckoutDocument, changesOfModule],
    }),
    useDiff: (checkout, path, stamp) => useCheckoutRead(checkout, stamp, {
      task: [WorktreeFileDiffDocument, diffOfTask],
      module: [ModuleFileDiffDocument, diffOfModule],
      more: { path },
    }),
    useWorktree: (ticketId, stamp) => useFreshRead({
      document: WorktreeStatusDocument, variables: { taskId: compactWorktrackerId(ticketId) },
      signal: acted, topic: ticketId, stamp, adapt: worktree,
    }),
    useMergePreview: (ticketId, destination, stamp) => useFreshRead({
      document: WorktreeMergePreviewDocument,
      variables: { taskId: compactWorktrackerId(ticketId), destinationBranch: destination },
      signal: acted, topic: ticketId, stamp, adapt: mergePreview,
    }),
    useConflict: (ticketId, stamp) => useFreshRead({
      document: WorktreeMergeRecoveryDocument, variables: { taskId: compactWorktrackerId(ticketId) },
      signal: acted, topic: ticketId, stamp, adapt: conflict,
    }),
  };
}
