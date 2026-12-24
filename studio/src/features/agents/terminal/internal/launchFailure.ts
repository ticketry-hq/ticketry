// A refused launch has to say *why* it was refused. The control plane answers
// with a stable policy code on the terminal create mutation; without this
// translation the surface shows `HTTP 400`, which reads as "something broke"
// for what is really a configuration decision the user can act on.

/** Codes worth a sentence. Anything else keeps its raw code. */
const LAUNCH_FAILURE_REASONS: Record<string, string> = {
  no_profile_selected: "Select a Studio launch profile before trying again.",
  ticket_closed: "This ticket is closed. Move it to an open state to start an agent.",
  // Terminal bytes come from the Rust tmux adapter over Tauri; browser-only
  // development has no channel to carry them.
  terminal_requires_desktop:
    "Terminals are available only in desktop Studio.",
  // ADR-0015: a binding naming a deactivated provider is blocked, never
  // silently substituted, so the message names the specific cause and fix.
  provider_not_activated:
    "Launch blocked: this launch configuration names a provider that is "
    + "deactivated. Activate it in Settings → Model configuration, or point "
    + "the configuration at an activated provider.",
  // Replacing a live agent refused at the end-previous-agents step; both the
  // interactive launch and Run Now paths surface this code bare.
  previous_agent_not_ended:
    "The previous agent could not be ended. Close its terminal session, then "
    + "try again.",
  // Chat refusals (D-10, D-31): no silent fallback, and no provider named.
  chat_host_unavailable: "Chat host is not running.",
  chat_provider_unsupported:
    "Chat runs only Claude and Codex agents; this stage uses another provider.",
  chat_profile_unsupported: "This stage uses a Codex profile, which Chat cannot run.",
  previous_run_unconfirmed:
    "The previous agent's chat has not confirmed it stopped. Try again shortly.",
  // A chat ticket run works in the ticket's own git checkout; a plain module
  // folder cannot host it, so the way out is a terminal run (S5 review).
  chat_folder_not_a_checkout: "Chat runs need a git checkout for this ticket.",
  module_folder_unusable:
    "The module's folder is missing or cannot be used. Check its folder, then try again.",
  // Raised by either host when its session does not start (a chat host's
  // Unsupported or Pending among them), so it names neither (S6 review #7).
  terminal_runtime_start_failed: "The agent's session did not start. Try again.",
  chat_launch_rejected: "The chat host refused to start this run.",
  chat_launch_failed: "The chat run could not be started.",
  // The start box: a picked model or Mac is never swapped for another one.
  launch_choice_invalid: "Ticketry can't start that model. Choose another one.",
  launch_note_too_long: "The note for the agent is too long. Shorten it, then try again.",
  antigravity_chat_only: "Antigravity models run in chat only.",
  launch_set_to_other_mac:
    "This ticket is set to run on another Mac. Start it from the ticket, or change where it runs.",
  launch_model_unavailable:
    "The chosen model isn't available on that Mac. Choose another model or Mac.",
  launch_mac_unavailable: "The Mac this ticket is set to run on can't be reached.",
  chat_account_unavailable: "That account is switched off or signed out in T3 Code.",
  prompt_delivery_failed: "The agent's prompt could not be delivered.",
};

const ZERO_PROVIDER_GUIDANCE =
  "To run agent work, activate a provider in Settings > Model configuration. "
  + "You can keep planning without one.";

function isZeroProviderRefusal(value: unknown): boolean {
  return typeof value === "string" && (
    (value === "no_activated_providers" || value.startsWith("no_activated_providers:")) ||
    /^No activated providers\b/i.test(value)
  );
}

/** Translate one control-plane launch code into what the user should read. */
export function launchFailureReason(code: string): string {
  return LAUNCH_FAILURE_REASONS[code] ?? code;
}

interface RequiredSkillFailure {
  code: "required_skill_unavailable";
  provider: string;
  skill: string;
  reason: string;
  detail: string;
  remediation: string;
}

function requiredSkillFailure(body: unknown): RequiredSkillFailure | null {
  if (!body || typeof body !== "object") return null;
  const value = body as Partial<RequiredSkillFailure>;
  return value.code === "required_skill_unavailable" &&
    typeof value.provider === "string" &&
    typeof value.skill === "string" &&
    typeof value.reason === "string" &&
    typeof value.detail === "string" &&
    typeof value.remediation === "string"
    ? (value as RequiredSkillFailure)
    : null;
}

function errorDetailFrom(body: unknown): { code: string | null; message: string | null } {
  if (!body || typeof body !== "object") return { code: null, message: null };
  // `unknown` is the GraphQL foundation's "no domain code" fallback; the
  // refusal's own message (carried as `detail`) is the readable reason.
  const rawCode = (body as { code?: unknown }).code;
  const bodyCode = rawCode === "unknown" ? null : rawCode;
  const detail = (body as { detail?: unknown }).detail;
  if (!detail || typeof detail !== "object") {
    return {
      code: typeof bodyCode === "string" && bodyCode
        ? bodyCode
        : typeof detail === "string" && detail
          ? detail
          : null,
      message: null,
    };
  }
  const { error, message } = detail as { error?: unknown; message?: unknown };
  return {
    code: typeof bodyCode === "string" && bodyCode
      ? bodyCode
      : typeof error === "string" && error
        ? error
        : null,
    message: typeof message === "string" && message ? message : null,
  };
}

/** What to write into the terminal when creating the run was refused. */
export function launchFailureMessage(error: unknown): string {
  const body =
    error && typeof error === "object" ? (error as { body?: unknown }).body : null;
  const requiredSkill = requiredSkillFailure(body);
  if (requiredSkill) {
    return `Required skill '${requiredSkill.skill}' is unavailable for ${requiredSkill.provider} (${requiredSkill.reason}): ${requiredSkill.detail} Next action: ${requiredSkill.remediation}`;
  }
  const { code, message } = errorDetailFrom(body);
  const detail = body && typeof body === "object"
    ? (body as { detail?: unknown }).detail
    : null;
  if (
    isZeroProviderRefusal(error) ||
    isZeroProviderRefusal(code) ||
    isZeroProviderRefusal(message) ||
    isZeroProviderRefusal(detail) ||
    isZeroProviderRefusal(error instanceof Error ? error.message : null)
  ) return ZERO_PROVIDER_GUIDANCE;
  if (code === "launch_unavailable" && message) {
    return `Launch unavailable: ${message}`;
  }
  if (code) return launchFailureReason(code);
  if (typeof error === "string") return launchFailureReason(error);
  // An Error whose message is a bare known code reads as its sentence too.
  return error instanceof Error ? launchFailureReason(error.message) : "launch_failed";
}
