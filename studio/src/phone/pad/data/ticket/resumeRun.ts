import {
  ResumeTerminalSessionDocument,
  TaskResumableTerminalSessionsDocument,
} from "../../../../features/agents/terminal/generated/terminalSessions.documents";
import { compactWorktrackerId } from "../../../../shared/api/generatedWorktracker";
import { studioApolloClient } from "../../../../shared/apollo/client";
import type { ActionResult } from "../../../data/phoneData";
import { refused } from "../../../data/actions/whenLive";

/** The size of a terminal nobody has opened yet; the Mac's own window sets the real one. */
const COLUMNS = 80;
const ROWS = 24;

/** Takes up an ended terminal agent again, on the Mac, in the folder it worked in. */
export async function resumeRun({ requestId, projectId, moduleId, ticketId, runId }: {
  requestId: string;
  projectId: string;
  moduleId: string;
  ticketId: string;
  runId: string;
}): Promise<ActionResult<{ runId: string }>> {
  const client = studioApolloClient();
  const sessions = client.readQuery({
    query: TaskResumableTerminalSessionsDocument, variables: { taskId: ticketId },
  })?.resumable_sessions;
  const source = sessions?.find((session) =>
    compactWorktrackerId(session.agent_run_id) === compactWorktrackerId(runId));
  if (!source?.agent) return refused("Your Mac can no longer take this up. Start a new one.");
  const { data } = await client.mutate({
    mutation: ResumeTerminalSessionDocument,
    variables: {
      clientRequestId: requestId,
      projectId,
      issueId: ticketId,
      moduleId,
      targetId: ticketId,
      kind: "task",
      provider: source.agent,
      workingDirectoryIdentity: `task:${compactWorktrackerId(ticketId)}`,
      columns: COLUMNS,
      rows: ROWS,
      resumeFromAgentRunId: source.agent_run_id,
      model: source.launch_model,
    },
  });
  return data
    ? { ok: true, value: { runId: data.terminal_session.agent_run_id } }
    : refused("Your Mac answered without an agent. Check it there.");
}
