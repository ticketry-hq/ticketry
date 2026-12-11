import { useEffect, useRef, useState } from "react";
import {
  moduleFolderSaveError,
  prepareDirectoryTrust,
} from "../../module-links";
import {
  clearWorktreeTrustDeferral,
  deferWorktreeTrust,
  isWorktreeTrustDeferred,
} from "./worktreeTrustDeferrals";

const DEFERRED_TRUST_ERROR =
  "Worktree trust was not approved. Retry to continue.";

interface WorktreeTrustOutcome {
  failure: string | null;
  deferred: boolean;
}

async function prepareWorktreeTrust(path: string): Promise<WorktreeTrustOutcome> {
  try {
    const approved = await prepareDirectoryTrust(path, undefined, {
      title: "Trust worktree?",
      subject: "worktree",
      confirmLabel: "Trust worktree",
    });
    return {
      failure: approved ? null : DEFERRED_TRUST_ERROR,
      deferred: !approved,
    };
  } catch (cause) {
    return {
      failure: moduleFolderSaveError(
        cause,
        "Could not prepare worktree trust. Retry to continue.",
      ),
      deferred: false,
    };
  }
}

export function useWorktreeTrust(taskId: string, statusKind: string | null, worktreePath: string | null) {
  const [trustError, setTrustError] = useState<string | null>(null);
  const [trustBusy, setTrustBusy] = useState(false);
  const inspection = useRef<{
    key: string;
    result: Promise<WorktreeTrustOutcome>;
  } | null>(null);

  useEffect(() => { setTrustError(null); }, [taskId, worktreePath]);

  useEffect(() => {
    if (!worktreePath) {
      inspection.current = null;
      if (statusKind) clearWorktreeTrustDeferral(taskId);
      return;
    }
    if (isWorktreeTrustDeferred(taskId, worktreePath)) {
      inspection.current = null;
      setTrustError(DEFERRED_TRUST_ERROR);
      setTrustBusy(false);
      return;
    }
    const key = `${taskId}\0${worktreePath}`;
    if (inspection.current?.key !== key) {
      inspection.current = {
        key,
        result: prepareWorktreeTrust(worktreePath),
      };
    }
    const current = inspection.current;
    let active = true;
    setTrustBusy(true);
    void current.result.then((outcome) => {
      if (!active) return;
      if (outcome.deferred) {
        deferWorktreeTrust(taskId, worktreePath);
      } else {
        clearWorktreeTrustDeferral(taskId, worktreePath);
      }
      setTrustError(outcome.failure);
      setTrustBusy(false);
    });
    return () => { active = false; };
  }, [statusKind, taskId, worktreePath]);

  const retryTrust = async () => {
    if (!worktreePath) return;
    clearWorktreeTrustDeferral(taskId, worktreePath);
    const result = prepareWorktreeTrust(worktreePath);
    inspection.current = { key: `${taskId}\0${worktreePath}`, result };
    setTrustBusy(true);
    setTrustError(null);
    const outcome = await result;
    if (inspection.current?.result !== result) return;
    if (outcome.deferred) {
      deferWorktreeTrust(taskId, worktreePath);
    } else {
      clearWorktreeTrustDeferral(taskId, worktreePath);
    }
    setTrustError(outcome.failure);
    setTrustBusy(false);
  };

  return { trustError, trustBusy, retryTrust };
}
