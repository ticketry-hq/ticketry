/**
 * What a person reads when the Mac said no, or said nothing. One plain
 * sentence per stable code, always with what to do next.
 */
import { RunNowRefusalError } from "../../../features/work-items/internal/runNowTransport";
import { RUN_NOW_TARGET_STATE } from "../../../features/work-items/runNowEligibility";
import { ApiError } from "../../../shared/api/errors";
import { FoundationGraphQlError } from "../../../shared/apollo/errorLink";
import { phoneLinkFailure } from "../../link/phoneLinkFailure";
import { isIpad } from "../../parts/device";
import type { ActionFailure, Connection } from "../phoneData";

export const OUTCOME_UNKNOWN =
  "Your Mac did not answer. It may have worked, so check before trying again.";

const REMOVED = `Your Mac no longer accepts this ${isIpad() ? "iPad" : "phone"}. Connect it again.`;
const NEEDS_UPDATE = "This app and Ticketry on your Mac are different versions. Update both.";
const REFUSED = "Ticketry on your Mac refused this. Check it there.";

const NO_AGENT_ON = "No agent is turned on. Turn on Claude or Codex in Ticketry on the Mac.";
const NOT_SET_UP = "No agent is set up for this state. Set one up in Ticketry on the Mac, or move the ticket.";
const AGENT_SETTINGS = "This state's agent settings do not work. Fix them in Ticketry on the Mac.";
const NO_CHAT_HOST = "Chat is not running on your Mac. Open Ticketry there and turn it on.";
const BOARD_CHANGED = "The ticket changed meanwhile. Look at it and try again.";
const OTHER_MAC = "This ticket's agent runs on another Mac, which has not answered. Wake that Mac, then try again.";
const SAVED_MODEL = "The model saved for this ticket cannot run on your Mac now. Pick an agent here instead.";
/** Also said when a repeated start finds that its first try never started. */
export const DID_NOT_START = "The agent did not start on your Mac. Try again.";
const NOT_SAVED = "Your Mac could not save this. Try again.";

const SENTENCES: Readonly<Record<string, string>> = {
  // Starting an agent.
  ticket_closed: "This ticket is finished. Move it back first to start an agent.",
  task_not_found: "This ticket is no longer on your Mac.",
  not_found: "This is no longer on your Mac.",
  module_id_required: "This ticket is not in a module. Put it in one in Ticketry on the Mac.",
  module_folder_unusable: "Its module's folder is missing on your Mac. Check it in Ticketry there.",
  chat_folder_not_a_checkout: "Its module's folder is not a Git folder. Link a Git folder in Ticketry on the Mac.",
  binding_not_configured: NOT_SET_UP,
  implementation_not_configured: `No agent is set up for ${RUN_NOW_TARGET_STATE}. Set one up in Ticketry on the Mac.`,
  prompt_not_configured: "This state has no instructions for an agent. Add them in Ticketry on the Mac.",
  no_activated_providers: NO_AGENT_ON,
  agent_not_configured: NOT_SET_UP,
  provider_not_activated: "This agent is turned off. Turn it on in Ticketry on the Mac, or pick the other one.",
  unknown_agent: AGENT_SETTINGS,
  unsupported_model: AGENT_SETTINGS,
  model_required: AGENT_SETTINGS,
  unsupported_reasoning: AGENT_SETTINGS,
  invalid_required_skills: AGENT_SETTINGS,
  required_skill_unavailable: "A skill this agent needs is missing on your Mac. Install it there.",
  previous_agent_not_ended: "The agent before this one is still stopping. Try again in a moment.",
  previous_run_unconfirmed: "The agent before this one is still stopping. Try again in a moment.",
  terminal_launch_busy: "An agent is already starting on this ticket. Wait a moment.",
  terminal_launch_conflict: "An agent is already starting on this ticket. Wait a moment.",
  launch_set_to_other_mac: "This ticket is set to run on another Mac. Start it there, or change that in Ticketry.",
  launch_choice_invalid: SAVED_MODEL,
  launch_model_unavailable: SAVED_MODEL,
  antigravity_chat_only: SAVED_MODEL,
  chat_host_unavailable: NO_CHAT_HOST,
  chat_provider_unsupported: "This agent cannot be steered from the phone. Start it in Ticketry on the Mac.",
  chat_profile_unsupported: "This state uses a Codex profile, which only runs on the Mac. Start it there.",
  chat_launch_rejected: DID_NOT_START,
  chat_launch_failed: DID_NOT_START,
  prompt_delivery_failed: DID_NOT_START,
  terminal_runtime_start_failed: DID_NOT_START,
  run_start_failed: DID_NOT_START,
  launch_unavailable: DID_NOT_START,
  run_now_unavailable: DID_NOT_START,

  // A conversation.
  invalid_input: "Your Mac could not use this message. Change it and try again.",
  terminal_launch_invalid: "Your Mac cannot start this here. Check the module in Ticketry on the Mac.",
  terminal_launch_unavailable: DID_NOT_START,
  terminal_launch_storage_failed: DID_NOT_START,
  conversation_title_invalid: "Type a name first.",
  conversation_title_ineligible: "This conversation has ended, so its name stays.",
  conversation_title_write_failed: NOT_SAVED,
  agent_run_close_failed: NOT_SAVED,
  agent_run_read_failed: NOT_SAVED,
  agent_run_end_unsupported: "This one runs in a terminal. Close it in Ticketry on the Mac.",

  // Build it now.
  run_now_not_eligible: "This only works for a story in Ideas without sub-tickets.",
  story_has_subtasks: "This story has sub-tickets, maybe archived ones. Start those instead.",

  // One at a time.
  subtree_run_not_enabled: "Sub-tickets cannot run from this state. Move the ticket, or start one of them.",
  graph_run_already_exists: "These sub-tickets are already running one at a time.",

  // Moving.
  illegal_transition: "The workflow does not allow this move.",
  transition_rejected: "The workflow does not allow this move.",
  human_only_transition: "Only a person can make this move. Do it in Ticketry on the Mac.",
  remote_workflow_in_flight: OTHER_MAC,
  remote_workflow_chat: OTHER_MAC,
  workflow_peer_unavailable: OTHER_MAC,
  workflow_peer_refused: "The Mac this ticket's agent runs on refused the move. Look at the agent there.",
  stale_revision: BOARD_CHANGED,
  conflict: BOARD_CHANGED,

  // Talking to an agent.
  run_not_found: "This agent has no chat on your Mac.",
  agent_run_not_found: "This agent is no longer on your Mac.",
  terminal_session_not_found: "This agent has already stopped.",
  request_closed: "This was already answered.",
  chat_refused: "The chat did not accept this. Open it on your Mac.",
  too_long: "This is too long to send. Make it shorter.",

  // The Mac itself cannot say how it went.
  outcome_pending: OUTCOME_UNKNOWN,
  request_identity_conflict: "This was already sent once. Check the ticket before trying again.",
};

export const CLOSED_SINCE = "This conversation was started, then closed. Try again to start a new one.";
const SENT_BEFORE = "This was sent before. Look for its conversation, or change the message to start another.";
const STARTING_ALREADY = "This conversation is already starting. Wait a moment.";

/** What the table says of a ticket, said of a conversation. */
const ABOUT_A_CONVERSATION: Readonly<Record<string, string>> = {
  not_found: "Its module is no longer on your Mac.",
  terminal_launch_busy: STARTING_ALREADY,
  terminal_launch_conflict: SENT_BEFORE,
  request_identity_conflict: SENT_BEFORE,
  chat_provider_unsupported: "This agent cannot be steered from the phone. Pick another one.",
  launch_model_unavailable: DID_NOT_START,
  launch_choice_invalid: DID_NOT_START,
};

/** Said of the state a ticket is in; Build it now asks about the one it goes to. */
const ABOUT_THE_STATE = new Set(["binding_not_configured", "agent_not_configured", "prompt_not_configured"]);

const sentence = (code: unknown): string =>
  (typeof code === "string" ? SENTENCES[code] : undefined) ?? REFUSED;

/** The Mac's own code: `code` on the error is narrowed to the ones the desktop knows. */
export const graphQlCode = (error: unknown): unknown =>
  error instanceof FoundationGraphQlError ? error.extensions.code ?? error.code : null;

function bodyCode(body: unknown): unknown {
  return body && typeof body === "object" ? (body as { code?: unknown }).code : null;
}

/** Whether the Mac answered. When it did not, the write may still have happened. */
export function isRefusal(error: unknown): boolean {
  const failure = phoneLinkFailure(error);
  if (failure) return failure.code !== "unreachable" && failure.reason !== "outcome_pending";
  return error instanceof FoundationGraphQlError
    || error instanceof RunNowRefusalError
    || error instanceof ApiError;
}

/** What the next try must do differently. Nothing, when it is not known how this one ended. */
export function retryNeeds(error: unknown): Pick<ActionFailure, "spent" | "moved"> {
  const code = phoneLinkFailure(error)?.reason ?? graphQlCode(error);
  if (code === "chat_launch_rejected" || code === "terminal_launch_conflict") return { spent: true };
  if (error instanceof RunNowRefusalError && hasMoved(error)) return { spent: true, moved: true };
  return {};
}

/**
 * {@link retryNeeds}, for a conversation. A Mac that reads its settings anew on
 * a repeat calls it a conflict once they changed. The first run stands, so a
 * new id would start a second agent on the same words.
 */
export const conversationRetryNeeds = (error: unknown): ReturnType<typeof retryNeeds> =>
  graphQlCode(error) === "terminal_launch_conflict" ? {} : retryNeeds(error);

/** Build it now moves the ticket before the agent starts, and the move stands when that fails. */
const hasMoved = (error: RunNowRefusalError) =>
  error.body.committed_state?.name === RUN_NOW_TARGET_STATE;

export function failureMessage(error: unknown): string {
  const failure = phoneLinkFailure(error);
  switch (failure?.code) {
    case "unreachable": return OUTCOME_UNKNOWN;
    case "removed": return REMOVED;
    case "needs_update": return NEEDS_UPDATE;
    case "code_refused":
    case "refused": return sentence(failure.reason);
  }
  if (error instanceof RunNowRefusalError) {
    const code = ABOUT_THE_STATE.has(error.body.code)
      ? "implementation_not_configured"
      : error.body.code;
    return hasMoved(error)
      ? `It moved to ${RUN_NOW_TARGET_STATE}. ${sentence(code)}`
      : sentence(code);
  }
  if (error instanceof ApiError) return sentence(bodyCode(error.body));
  if (error instanceof FoundationGraphQlError) return sentence(graphQlCode(error));
  return OUTCOME_UNKNOWN;
}

/** {@link failureMessage}, for a conversation that did not start. */
export function conversationStartMessage(error: unknown): string {
  const code = graphQlCode(error);
  const own = typeof code === "string" ? ABOUT_A_CONVERSATION[code] : undefined;
  return !phoneLinkFailure(error) && own ? own : failureMessage(error);
}

/** Why nothing can be changed now, or null while the Mac is connected. */
export function notConnectedMessage(connection: Connection): string | null {
  switch (connection.state) {
    case "live": return null;
    case "connecting": return "Still connecting to your Mac. Try again in a moment.";
    case "offline": return "Your Mac is offline. Try again when it is back.";
    case "removed": return REMOVED;
    case "needs_update": return NEEDS_UPDATE;
  }
}
