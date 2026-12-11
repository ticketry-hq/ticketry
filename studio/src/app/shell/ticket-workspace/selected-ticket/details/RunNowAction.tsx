import { useEffect } from "react";
import { useLaunchModuleFolder } from "../../../../../features/board-sharing/useLaunchModuleFolder";
import { useHasLiveTaskChat } from "../../../../../features/agent-chat";
import type { IssueType, State, WorkItem } from "../../../../../shared/api/types";
import {
  isRunNowEligible,
  registerRunNowCommand,
  startRunNow,
  useRunNowPending,
  useRunNowTransitions,
} from "../../../../../features/work-items";
import {
  RunSplitButton,
  useRunHostOverride,
  useRunHostChip,
} from "../../../../../features/agents/run-host";
import { KeyBadge } from "../../../../../shared/ui/KeyChordHint";
import { useGlobalShortcutLabel } from "../../../../navigation/useGlobalShortcutLabel";

export function RunNowAction({
  item,
  moduleId,
  states,
  issueTypes,
}: {
  item: WorkItem;
  moduleId: string | null;
  states: readonly State[];
  issueTypes: readonly IssueType[];
}) {
  const issueType = issueTypes.find((candidate) => candidate.id === item.issue_type);
  const currentState = states.find((candidate) => candidate.id === item.state);
  const transitions = useRunNowTransitions(
    item.project_id,
    item.issue_type,
    issueType?.name === "Story" && currentState?.name === "Ideas",
  );
  const pending = useRunNowPending(item.id);
  const folder = useLaunchModuleFolder(moduleId, item.id);
  const shortcut = useGlobalShortcutLabel("run-now");
  const override = useRunHostOverride();
  const hasLiveChat = useHasLiveTaskChat(item.id);
  const hostChip = useRunHostChip();
  const addByDefault = hasLiveChat && hostChip.kind === "host" && hostChip.label === "Chat";
  const eligible = isRunNowEligible(item, states, issueTypes, transitions);
  const launchFolder = folder.launch;
  // The shortcut takes the button's path, Module folder step included.
  useEffect(() => {
    if (!eligible) return;
    return registerRunNowCommand(item.id, () => void launchFolder(() => startRunNow(item, moduleId)));
  }, [eligible, item, launchFolder, moduleId]);
  if (!eligible) return null;

  return (
    <>
      <RunSplitButton
        name={addByDefault ? "Run now · add chat" : "Run now"}
        addingChat={hasLiveChat}
        pendingLabel="Running now…"
        pending={pending || folder.pending}
        onRun={() => void launchFolder(() => startRunNow(item, moduleId))}
        onChoose={(host, environmentId) => void folder.launch(() => startRunNow(item, moduleId, host, ...(environmentId ? [environmentId] : [])))}
        override={override}
      >
        {pending ? "Running now…" : addByDefault ? "Run now · add chat" : "Run now"}
        {shortcut && !pending ? <KeyBadge>{shortcut}</KeyBadge> : null}
      </RunSplitButton>
      {folder.prompt}
    </>
  );
}
