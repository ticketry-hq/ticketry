/** Sends one Git request over the operations Ticketry on the Mac already has. */
import {
  abortTaskWorktreeMerge,
  cleanupTaskWorktree,
  commitModuleChanges,
  commitTaskChanges,
  createModulePullRequest,
  createTaskPullRequest,
  finishTaskWorktreeMerge,
  followUpTaskPullRequest,
  mergeTaskWorktree,
  prepareTaskPullRequestMerge,
  pushModuleChanges,
  pushTaskChanges,
  replaceTaskPullRequest,
} from "../../../../features/agents/worktrees/internal/changesTransport";
import { requestWorktreeCreate } from "../../../../features/agents/worktrees/internal/createTransport";
import { requestWorktreeDiscard } from "../../../../features/agents/worktrees/internal/discardTransport";
import type { DiscardResult } from "../../../../features/agents/worktrees/internal/types";
import { compactWorktrackerId } from "../../../../shared/api/generatedWorktracker";
import { FoundationGraphQlError } from "../../../../shared/apollo/errorLink";
import { failureMessage, isRefusal } from "../../../data/actions/refusalMessages";
import { phoneLinkFailure } from "../../../link/phoneLinkFailure";
import type { GitAnswer, GitRequest } from "./gitAction";

export async function performGitAction(request: GitRequest, operationId: string): Promise<GitAnswer> {
  try {
    return await send(request, operationId);
  } catch (error) {
    if (!isRefusal(error)) return { kind: "silence" };
    const answered = !phoneLinkFailure(error) && error instanceof FoundationGraphQlError;
    return {
      kind: "refused",
      message: answered ? error.message : failureMessage(error),
      code: answered && typeof error.extensions.code === "string" ? error.extensions.code : null,
    };
  }
}

const DONE: GitAnswer = { kind: "done" };

const opened = ({ url }: { url: string }): GitAnswer => ({ kind: "done", url });

/** The Mac may answer that it left the folder where it was, and why. */
const removal = ({ removed, reason, status }: DiscardResult): GitAnswer =>
  !removed && status?.kind === "worktree"
    ? { kind: "refused", message: reason || "Your Mac kept the worktree.", code: null }
    : DONE;

async function send(request: GitRequest, operationId: string): Promise<GitAnswer> {
  const { moduleId, ticketId } = request.checkout;
  if (ticketId === null) return sendForModule(request, compactWorktrackerId(moduleId), operationId);
  const ticket = compactWorktrackerId(ticketId);
  switch (request.action) {
    case "commit":
      await commitTaskChanges(ticket, operationId);
      return DONE;
    case "push":
      await pushTaskChanges(ticket, operationId);
      return DONE;
    case "createPullRequest": return opened(await createTaskPullRequest(ticket, operationId));
    case "replacePullRequest": return opened(await replaceTaskPullRequest(ticket, operationId));
    case "followUpPullRequest": return opened(await followUpTaskPullRequest(ticket, operationId));
    case "prepareMerge":
      await prepareTaskPullRequestMerge(ticket, operationId);
      return DONE;
    case "merge": {
      const { outcome } = await mergeTaskWorktree(ticket, operationId, request.destination, request.token);
      return { kind: "done", conflicted: outcome === "conflicted" };
    }
    case "finishMerge":
    case "abortMerge": {
      const recover = request.action === "finishMerge" ? finishTaskWorktreeMerge : abortTaskWorktreeMerge;
      const { outcome } = await recover(ticket, operationId);
      return outcome === "merged" || outcome === "aborted"
        ? { kind: "recovery", outcome }
        : { kind: "silence" };
    }
    case "createWorktree":
      await requestWorktreeCreate(ticket, operationId);
      return DONE;
    case "discardWorktree":
      return removal(await requestWorktreeDiscard(ticket, operationId));
    case "cleanUpWorktree":
      await cleanupTaskWorktree(ticket, operationId);
      return DONE;
  }
}

async function sendForModule(
  request: GitRequest,
  moduleId: string,
  operationId: string,
): Promise<GitAnswer> {
  switch (request.action) {
    case "commit":
      await commitModuleChanges(moduleId, operationId);
      return DONE;
    case "push":
      await pushModuleChanges(moduleId, operationId);
      return DONE;
    case "createPullRequest": return opened(await createModulePullRequest(moduleId, operationId));
    default: throw new Error(`The module's own folder has no ${request.action}.`);
  }
}
