import { reopenChatConversation, type ForegroundOwner } from "../agents/terminal";
import { selectChatTab } from "../workspace-state/selectChatTab";

const reopening = new Set<string>();

/** Bring the same run back, selecting it only while the workspace still owns the action. */
export async function reopenChat({
  bucket,
  owner,
  runId,
  isCurrent,
}: {
  bucket: string;
  owner: ForegroundOwner;
  runId: string;
  isCurrent: () => boolean;
}): Promise<boolean> {
  if (reopening.has(runId)) return false;
  reopening.add(runId);
  try {
    await reopenChatConversation(runId);
    if (!isCurrent()) return false;
    selectChatTab({ bucket, owner, runId, sessionId: null, preserveOutsideActivity: true });
    return true;
  } finally {
    reopening.delete(runId);
  }
}
