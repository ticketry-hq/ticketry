import type { OperationVariables } from "@apollo/client";
import type { TypedDocumentNode } from "@graphql-typed-document-node/core";

import { WorktreeChangesDocument } from "../../../../features/agents/worktrees/generated/worktreeChanges.documents";
import { WorktreeMergePreviewDocument } from "../../../../features/agents/worktrees/generated/worktreeMergePreview.documents";
import { WorktreeMergeRecoveryDocument } from "../../../../features/agents/worktrees/generated/worktreeMergeRecovery.documents";
import { WorktreeStatusDocument } from "../../../../features/agents/worktrees/generated/worktreeStatus.documents";
import { compactWorktrackerId } from "../../../../shared/api/generatedWorktracker";
import { studioApolloClient } from "../../../../shared/apollo/client";
import { isRefusal } from "../../../data/actions/refusalMessages";
import { usePhoneSession } from "../../../data/phoneSession";
import type { GitRequest, GitVerdict } from "./gitAction";
import { gitVerdict, NOTHING_KNOWN, type GitFacts } from "./gitVerdict";
import { PhoneModuleCheckoutDocument } from "./generated/phoneModuleCheckout.documents";

type Read = <Data, Variables extends OperationVariables>(
  document: TypedDocumentNode<Data, Variables>,
  variables: Variables,
) => Promise<Data | null>;

/** Between two tries of a Mac that is connected and still says nothing. */
const PAUSE_MS = 3_000;

const asShown: Read = async (query, variables) =>
  studioApolloClient().cache.readQuery({ query, variables });

/** Null where the Mac refuses, as it does for a worktree that is gone. Throws when it is silent. */
const asItIsNow: Read = async (query, variables) => {
  try {
    const { data } = await studioApolloClient().query({
      query, variables, fetchPolicy: "network-only", context: { queryDeduplication: false },
    });
    return data ?? null;
  } catch (error) {
    if (isRefusal(error)) return null;
    throw error;
  }
};

async function facts(request: GitRequest, read: Read): Promise<GitFacts> {
  const { moduleId, ticketId } = request.checkout;
  if (ticketId === null) {
    const answer = await read(PhoneModuleCheckoutDocument, { moduleId: compactWorktrackerId(moduleId) });
    const checkout = answer?.module_version_control.checkout;
    return checkout
      ? { ...NOTHING_KNOWN, dirty: checkout.dirty, commits: checkout.committed_count, unpushed: checkout.unpushed_count }
      : NOTHING_KNOWN;
  }
  const taskId = compactWorktrackerId(ticketId);
  const [changes, status, recovery, preview] = await Promise.all([
    read(WorktreeChangesDocument, { taskId }),
    read(WorktreeStatusDocument, { taskId }),
    read(WorktreeMergeRecoveryDocument, { taskId }),
    request.action === "merge"
      ? read(WorktreeMergePreviewDocument, { taskId, destinationBranch: request.destination })
      : null,
  ]);
  const task = changes?.worktree_changes;
  const worktree = status?.worktree_status;
  const merge = recovery?.worktree_merge_recovery;
  return {
    dirty: task?.dirty ?? null,
    commits: task?.committed_count ?? null,
    unpushed: task?.unpushed_count ?? null,
    pullRequestUrl: task?.pull_request?.url ?? task?.pull_request_url ?? null,
    worktree: worktree?.kind ?? null,
    base: worktree?.base_branch ?? null,
    ahead: worktree?.ahead ?? null,
    merge: merge ? { id: merge.operation_id, outcome: merge.outcome } : null,
    destinationCommit: preview?.worktree_merge_preview.destination_commit ?? null,
  };
}

/** What the screen shows of the checkout as the person asks for something. */
export const rememberGitFacts = (request: GitRequest) => facts(request, asShown);

/** Asks a Mac that never answered how the work went, as soon as it can be asked. */
export async function checkGitAction(request: GitRequest, before: GitFacts): Promise<GitVerdict> {
  for (;;) {
    await connected();
    try {
      return gitVerdict(request, before, await facts(request, asItIsNow));
    } catch {
      await new Promise((resolve) => setTimeout(resolve, PAUSE_MS));
    }
  }
}

function connected(): Promise<void> {
  if (usePhoneSession.getState().connection.state === "live") return Promise.resolve();
  return new Promise((resolve) => {
    const stop = usePhoneSession.subscribe(({ connection }) => {
      if (connection.state !== "live") return;
      stop();
      resolve();
    });
  });
}
