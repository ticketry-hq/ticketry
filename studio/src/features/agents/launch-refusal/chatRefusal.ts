import { attachedLaunchNow, T3_CODE_NOT_RUNNING } from "../../agent-chat";
import { chatServerSwitchPendingNow, SERVER_COPY } from "../../agent-chat/server-mode";
import { chatDeviceRefusalMessage } from "../../agent-chat/server-mode/useChatDeviceChoices";
import { launchFailureMessage } from "../terminal";

/** A way out of a chat refusal that does not loop back to the same refusal. */
export type ChatRefusalAction = "retry" | "run_in_terminal" | "end_previous_run";

export interface ChatRefusal {
  readonly code: string;
  readonly message: string;
  readonly actions: readonly ChatRefusalAction[];
  /** The live chat run to end first, for `end_previous_run`. */
  readonly previousRunId: string | null;
}

/**
 * A live chat run, and no chat host installed to stop it (S3): every run on
 * the ticket, on either host, is refused alike until a person ends it, so
 * Retry and Run in terminal would only loop. Ending needs no host.
 */
export const LIVE_CHAT_INCUMBENT_MESSAGE =
  "The previous chat agent is still live and no chat host is running to stop it. "
  + "End it, then try again.";

/** The detail Rust gives that refusal: `<run>: live, no chat host installed`. */
const LIVE_INCUMBENT_DETAIL = /^(.+): live, no chat host installed$/;

const CHAT_REFUSAL_ACTIONS: Record<string, readonly ChatRefusalAction[]> = {
  chat_host_unavailable: ["retry", "run_in_terminal"],
  chat_provider_unsupported: ["run_in_terminal"],
  chat_profile_unsupported: ["run_in_terminal"],
  // Never Retry: the folder will not become a checkout by trying again.
  chat_folder_not_a_checkout: ["run_in_terminal"],
  previous_run_unconfirmed: ["retry"],
  // The chat host refused the thread; trying the same host again would only
  // be refused again.
  chat_launch_rejected: ["run_in_terminal"],
};

/**
 * Codes either host raises, a chat refusal only when the run was a chat run:
 * on a terminal run, 'Run in terminal' would loop back to the same failure.
 */
const CHAT_RUN_FAILURE_ACTIONS: Record<string, readonly ChatRefusalAction[]> = {
  terminal_runtime_start_failed: ["run_in_terminal"],
};

export function isChatRefusalCode(code: string | null | undefined): boolean {
  return typeof code === "string" && code in CHAT_REFUSAL_ACTIONS;
}

/**
 * What a chat refusal says and offers (D-10, D-31), or null for any other
 * code. `detail` identifies the incumbent when an automation attempt could
 * not end the Workflow chat. `chatRun` says the
 * refused launch was on the chat host, for codes either host raises. In an
 * attached launch `chat_host_unavailable` says T3 Code is not running; its
 * ways out stay Retry (the launch again) and Run in terminal, never a
 * restart.
 */
export function chatRefusalFor(
  code: string | null | undefined,
  {
    detail = null,
    chatRun = false,
    chatEnvironmentId,
    attached = attachedLaunchNow(),
    switchPending = chatServerSwitchPendingNow(),
  }: {
    detail?: string | null;
    chatRun?: boolean;
    chatEnvironmentId?: string;
    /** This launch uses the person's own T3 Code; read from the install row when not given. */
    attached?: boolean;
    /** A chat-server switch waits for a restart; read from the chat-server row when not given. */
    switchPending?: boolean;
  } = {},
): ChatRefusal | null {
  if (chatRun && code && code in CHAT_RUN_FAILURE_ACTIONS) {
    return {
      code,
      message: launchFailureMessage(code),
      actions: CHAT_RUN_FAILURE_ACTIONS[code]!,
      previousRunId: null,
    };
  }
  if (!code || !isChatRefusalCode(code)) return null;
  if (code === "chat_host_unavailable") {
    const incumbent = detail?.match(LIVE_INCUMBENT_DETAIL)?.[1];
    if (incumbent) {
      return {
        code,
        message: LIVE_CHAT_INCUMBENT_MESSAGE,
        actions: ["end_previous_run"],
        previousRunId: incumbent,
      };
    }
  }
  const deviceRefusal = (chatRun || chatEnvironmentId) && code === "chat_host_unavailable"
    ? chatDeviceRefusalMessage(chatEnvironmentId)
    : undefined;
  if (code === "chat_host_unavailable" && switchPending) {
    // Plan D17: every Chat launch is refused until the restart, so Retry
    // would only be refused again.
    return { code, message: SERVER_COPY.switchPending, actions: ["run_in_terminal"], previousRunId: null };
  }
  return {
    code,
    // An attached launch names T3 Code.
    message: deviceRefusal ?? (attached && code === "chat_host_unavailable" ? T3_CODE_NOT_RUNNING : launchFailureMessage(code)),
    actions: CHAT_REFUSAL_ACTIONS[code]!,
    previousRunId: null,
  };
}

/** The stable code a launch refusal carries: a bare string (desktop) or a body's `code`. */
export function launchRefusalCode(error: unknown): string | null {
  if (typeof error === "string") return error;
  const body = error && typeof error === "object"
    ? (error as { body?: unknown }).body
    : null;
  const code = body && typeof body === "object" ? (body as { code?: unknown }).code : null;
  return typeof code === "string" ? code : null;
}
