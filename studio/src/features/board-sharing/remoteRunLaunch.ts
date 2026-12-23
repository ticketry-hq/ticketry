import { studioRuntime } from "../../runtime";
import { launchPickFields, type LaunchPick } from "../../runtime/launchOptions";
import { compactWorktrackerId } from "../../shared/api/generatedWorktracker";
import { createApolloStore } from "../../shared/apollo/localState";
import { toast, useClientStore } from "../../state/clientStore";
import { launchFailureMessage } from "../agents/terminal";
import { isChatHostedRun, isLiveAgentRunState, readAgentStatusHolding, subscribeAgentStatusHolding } from "../agents/status";
import { selectChatTab } from "../workspace-state/selectChatTab";
import { boardRunDestinationLabel, type BoardRunDestination } from "./boardRunDestinations";
import { localBoardMac } from "./boardSharingState";

const OBSERVATION_WAIT_MS = 30_000;

const operations = createApolloStore<Record<string, { id: string; inFlight: boolean }>>(
  "board-remote-launch-operations", () => ({}),
);

const PENDING_LAUNCH_PREFIX = "ticketry:board-remote-launch:";
const REQUEST_ID = /^[a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12}$/i;

function savedRequest(key: string): string | undefined {
  try {
    const request = localStorage.getItem(PENDING_LAUNCH_PREFIX + key);
    if (request && REQUEST_ID.test(request)) return request;
  } catch { /* Live retries still use the current Apollo holding. */ }
}

function persistRequest(key: string, request: string, settled = false) {
  try {
    const entry = PENDING_LAUNCH_PREFIX + key;
    if (!settled) localStorage.setItem(entry, request);
    else if (savedRequest(key) === request) localStorage.removeItem(entry);
  } catch { /* A storage failure does not change the native outcome. */ }
}

function refusal(mac: string, code: string): string | null {
  switch (code) {
    case "ticket_closed": return launchFailureMessage(code);
    case "remote_launch_not_accepted": return `${mac} doesn’t accept launches from other machines.`;
    case "module_folder_unusable": return `Choose a Module folder on ${mac} before running there.`;
    case "provider_sign_in_unavailable": return `Sign in to the agent provider on ${mac} before running there.`;
    case "chat_host_unavailable": return `T3 Code is unavailable on ${mac}.`;
    case "chat_provider_unsupported": return `The selected provider can’t run in T3 Code on ${mac}.`;
    case "chat_profile_unsupported": return `The selected profile can’t run in T3 Code on ${mac}.`;
    case "chat_folder_not_a_checkout": return `Choose a Module folder with a Git checkout on ${mac}.`;
    case "remote_launch_pipeline_unsupported": return `Stage Pipeline runs can’t start on ${mac}.`;
    case "remote_launch_peer_unavailable":
    case "remote_launch_destination_unavailable": return `Ticketry couldn’t connect to ${mac}.`;
    case "remote_launch_person_mismatch": return `Check this Mac’s Board Person before starting a run on ${mac}.`;
    case "remote_launch_invalid_request": return `Ticketry couldn’t identify this ticket for ${mac}.`;
    case "launch_model_unavailable": return `${mac} doesn’t have the chosen model. Choose another model or Mac.`;
    case "chat_account_unavailable": return `The chosen account is switched off or signed out in T3 Code on ${mac}.`;
    case "remote_launch_ticket_behind": return `${mac} doesn’t have this ticket’s latest changes yet. Try again in a moment.`;
    case "remote_launch_request_conflict": return `This launch request conflicts with an earlier request on ${mac}.`;
    default: return null;
  }
}

function openObservedChat(issueId: string, macId: string, sourceRunId: string): () => void {
  const issue = compactWorktrackerId(issueId);
  const inspect = () => {
    const holding = readAgentStatusHolding();
    const run = Object.values(holding.runs).find((run) => {
      const location = run.board_location;
      return isChatHostedRun(run) && location?.remote === true && location.mac_id === macId &&
        location.source_run_id === sourceRunId && run.task_id !== null &&
        compactWorktrackerId(run.task_id) === issue;
    });
    if (!run) return;
    stop();
    if (run.closed_at || !isLiveAgentRunState(run.state)) return;
    const workspace = useClientStore.getState();
    if (workspace.selectedTaskId && compactWorktrackerId(workspace.selectedTaskId) === issue) {
      selectChatTab({ bucket: issueId, owner: "studio", runId: run.agent_run_id, sessionId: null });
    }
  };
  const unsubscribe = subscribeAgentStatusHolding(inspect);
  const expiry = setTimeout(stop, OBSERVATION_WAIT_MS);

  function stop() {
    unsubscribe();
    clearTimeout(expiry);
  }
  inspect();
  return stop;
}

export async function launchOnBoardMac(
  issueId: string, destination: BoardRunDestination,
  retry: (requestId: string) => void, retryId?: string,
  { pick, onLaunched }: { readonly pick?: LaunchPick; readonly onLaunched?: () => void } = {},
): Promise<(() => void) | null> {
  const runtime = studioRuntime().boardSharing;
  if (!runtime?.launchOnMac) return null;
  const originMac = localBoardMac();
  const key = JSON.stringify([originMac, compactWorktrackerId(issueId), destination.macId]);
  const saved = originMac && savedRequest(key);
  const previous = operations.getState()[key] ?? (saved ? { id: saved, inFlight: false } : undefined);
  if (previous?.inFlight || (retryId && previous?.id !== retryId)) return null;
  const requestId = previous?.id ?? crypto.randomUUID();
  if (originMac) persistRequest(key, requestId);
  operations.setState({ [key]: { id: requestId, inFlight: true } });
  const keep = (message: string, waiting = false) => {
    operations.setState({ [key]: { id: requestId, inFlight: false } });
    const actions = [{ label: "Retry", run: () => retry(requestId) }];
    if (waiting) toast.warning(message, actions);
    else toast.error(message, actions);
    return null;
  };
  const finish = () => {
    if (originMac) persistRequest(key, requestId, true);
    operations.setState(({ [key]: _settled, ...remaining }) => remaining, true);
  };
  const label = boardRunDestinationLabel(destination);
  const uncertain = `Couldn’t confirm the launch on ${label}.`;
  let result;
  try {
    result = await runtime.launchOnMac({ issueId, boardMacId: destination.macId, requestId, ...launchPickFields(pick) });
  } catch {
    return keep(uncertain);
  }
  if (result.kind === "refused") {
    const macName = destination.identitySuffix ? label : result.macName;
    if (result.code === "terminal_launch_busy") {
      return keep(`A launch is already starting on ${macName}.`, true);
    }
    // The peer resolves the ticket in its own copy of the Board, and refuses
    // before it records a launch. Retry can succeed once sync catches up.
    if (result.code === "task_not_found") {
      return keep(`This ticket hasn’t synced to ${macName} yet.`, true);
    }
    const message = refusal(macName, result.code);
    if (!message) return keep(uncertain);
    // A subsequent failed dial cannot settle an earlier request that may
    // already have committed on the peer.
    if (previous && ["remote_launch_peer_unavailable", "remote_launch_destination_unavailable", "remote_launch_person_mismatch", "remote_launch_not_accepted"].includes(result.code)) {
      return keep(`${message} ${uncertain}`);
    }
    finish();
    toast.error(message);
    return null;
  }
  finish();
  onLaunched?.();
  toast.success(previous
    ? `Launch confirmed on ${label}.`
    : `Agent run started on ${label}.`);
  return result.host === "t3_thread" ? openObservedChat(issueId, destination.macId, result.runId) : null;
}
