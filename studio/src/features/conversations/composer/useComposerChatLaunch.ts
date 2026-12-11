import { useEffect, useRef } from "react";
import { apiErrorMessage } from "../../../shared/api/errors";
import { attachedLaunchNow, T3_CODE_NOT_RUNNING } from "../../agent-chat";
import { chatDeviceRefusalMessage } from "../../agent-chat/server-mode/useChatDeviceChoices";
import { chatServerSwitchPendingNow, SERVER_COPY } from "../../agent-chat/server-mode";
import { launchChatConversation, type ChatLaunchResult } from "../../agents/terminal";
import {
  notifyConversationLaunchFailure,
  notifyConversationLaunchUnconfirmed,
  withSelectedModuleFolder,
} from "../../studio/modals/PlanFeature";
import {
  heldChatRequest,
  IDLE_CHAT_LAUNCH,
  useConversationComposerStore,
  type ComposerChatLaunch,
  type HeldChatRequest,
} from "./conversationComposerStore";

/**
 * How long Start reads "Starting…" before the composer says the chat host has
 * not answered. The request is still open then, so Start stays disabled until
 * it settles: a second Start could create a second chat.
 */
export const CHAT_START_TIMEOUT_MS = 30_000;

export interface ChatLaunchRequest extends HeldChatRequest {
  readonly prompt: string;
  /** Whether a chat may be tried: Ready, or a status not yet known (the server decides). */
  readonly hostReady: boolean;
  readonly deviceRefusal?: string;
}

/**
 * The composer on screen, if any: a late answer reaches the composer that is
 * open now, which may not be the one that pressed Start.
 */
let mountedComposer: { readonly launched: () => void } | null = null;

/**
 * What a chat refused for a host that is not running says: a pending
 * chat-server switch needs a restart (plan D17); an attached launch names
 * T3 Code; otherwise the default.
 */
function notRunningMessage(): string | undefined {
  if (chatServerSwitchPendingNow()) return SERVER_COPY.switchPending;
  if (attachedLaunchNow()) return T3_CODE_NOT_RUNNING;
  return undefined;
}

function store() {
  return useConversationComposerStore;
}

function setLaunch(chatLaunch: ComposerChatLaunch): void {
  store().setState({ chatLaunch });
}

async function run(
  projectId: string,
  moduleId: string,
  request: ChatLaunchRequest,
): Promise<void> {
  const held: HeldChatRequest = {
    hostChoice: request.hostChoice,
    provider: request.provider,
    chatEnvironmentId: request.chatEnvironmentId,
  };
  const current = store().getState().chatLaunchAttempt + 1;
  store().setState({ chatLaunchAttempt: current, chatLaunch: { kind: "pending", request: held } });
  const isCurrent = () => store().getState().chatLaunchAttempt === current;
  const timer = setTimeout(() => {
    if (isCurrent() && store().getState().chatLaunch.kind === "pending") {
      setLaunch({ kind: "timed_out", request: held });
    }
  }, CHAT_START_TIMEOUT_MS);
  let outcome: ChatLaunchResult;
  try {
    outcome = await launchChatConversation(
      {
        projectId,
        moduleId,
        prompt: request.prompt,
        ...(request.provider ? { provider: request.provider } : {}),
        ...(request.chatEnvironmentId ? { chatEnvironmentId: request.chatEnvironmentId } : {}),
      },
      request.hostReady,
      request.deviceRefusal ?? chatDeviceRefusalMessage(request.chatEnvironmentId) ?? notRunningMessage(),
    );
  } catch (error) {
    // Nothing says where this failed, so the chat may exist: never offer a terminal.
    outcome = { kind: "unconfirmed", message: apiErrorMessage(error) };
  } finally {
    clearTimeout(timer);
  }
  if (!isCurrent()) return;
  if (outcome.kind === "launched") {
    setLaunch(IDLE_CHAT_LAUNCH);
    // The prompt was sent: it must not come back as a draft to send again.
    if (mountedComposer) mountedComposer.launched();
    else store().getState().setDraft("");
    return;
  }
  if (mountedComposer) {
    setLaunch(
      outcome.kind === "refused"
        ? { kind: "refused", refusal: outcome.refusal }
        : { kind: "unconfirmed", message: outcome.message },
    );
    return;
  }
  // Closed meanwhile: the answer becomes a notice, so it is never lost.
  setLaunch(IDLE_CHAT_LAUNCH);
  if (outcome.kind === "refused") notifyConversationLaunchFailure(outcome.refusal.message);
  else notifyConversationLaunchUnconfirmed(outcome.message);
}

/**
 * The composer's chat launch: Pending while the chat host answers, then
 * success (the open composer closes), a refusal shown in place, an
 * unconfirmed failure, or a timeout after `CHAT_START_TIMEOUT_MS`. The
 * state lives in the composer store, so a composer closed and reopened while
 * a start is open still holds Start. A missing module folder opens the folder
 * gate first and launches when it saves.
 */
export function useComposerChatLaunch(onLaunched: () => void): {
  readonly state: ComposerChatLaunch;
  /** A chat request is open: Pending, or past the timeout and still unanswered. */
  readonly inFlight: boolean;
  readonly start: (request: ChatLaunchRequest) => void;
  readonly dismiss: () => void;
} {
  const state = useConversationComposerStore((s) => s.chatLaunch);
  const launched = useRef(onLaunched);
  launched.current = onLaunched;

  useEffect(() => {
    const composer = { launched: () => launched.current() };
    mountedComposer = composer;
    return () => {
      if (mountedComposer === composer) mountedComposer = null;
    };
  }, []);

  return {
    state,
    inFlight: heldChatRequest(state) !== null,
    start: (request) => {
      // Read the store, not the render: a second press in the same tick is refused too.
      if (heldChatRequest(store().getState().chatLaunch)) return;
      withSelectedModuleFolder((projectId, moduleId) => {
        void run(projectId, moduleId, request);
      });
    },
    dismiss: () => {
      const { kind } = store().getState().chatLaunch;
      if (kind === "refused" || kind === "unconfirmed") setLaunch(IDLE_CHAT_LAUNCH);
    },
  };
}
