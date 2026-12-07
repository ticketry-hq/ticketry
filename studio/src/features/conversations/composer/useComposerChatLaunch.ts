import { useEffect, useRef, useState } from "react";
import {
  launchChatConversation,
  launchFailureMessage,
  type ChatLaunchRefusal,
  type ChatLaunchResult,
  type TerminalProvider,
} from "../../agents/terminal";
import {
  notifyConversationLaunchFailure,
  withSelectedModuleFolder,
} from "../../studio/modals/PlanFeature";

/**
 * How long Start reads "Starting…" before the composer says the chat host has
 * not answered. The request is still open then, so Start stays disabled until
 * it settles: a second Start could create a second chat.
 */
export const CHAT_START_TIMEOUT_MS = 30_000;

export type ComposerChatLaunch =
  | { readonly kind: "idle" }
  | { readonly kind: "pending" }
  | { readonly kind: "refused"; readonly refusal: ChatLaunchRefusal }
  | { readonly kind: "timed_out" };

const IDLE: ComposerChatLaunch = { kind: "idle" };

export interface ChatLaunchRequest {
  readonly prompt: string;
  readonly provider: TerminalProvider | undefined;
  /** Whether a chat may be tried: Ready, or a status not yet known (the server decides). */
  readonly hostReady: boolean;
}

/**
 * The composer's chat launch: Pending while the chat host answers, then
 * success (the caller closes the composer), a refusal shown in place, or a
 * timeout after `CHAT_START_TIMEOUT_MS`. A missing module folder opens the
 * folder gate first and launches when it saves. A refusal that arrives after
 * the composer closed becomes a notice, so it is never lost.
 */
export function useComposerChatLaunch(onLaunched: () => void): {
  readonly state: ComposerChatLaunch;
  /** A chat request is open: Pending, or past the timeout and still unanswered. */
  readonly inFlight: boolean;
  readonly start: (request: ChatLaunchRequest) => void;
  readonly dismiss: () => void;
} {
  const [state, setState] = useState<ComposerChatLaunch>(IDLE);
  const mounted = useRef(true);
  const attempt = useRef(0);
  const launched = useRef(onLaunched);
  launched.current = onLaunched;

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  async function run(
    projectId: string,
    moduleId: string,
    request: ChatLaunchRequest,
  ): Promise<void> {
    const current = ++attempt.current;
    if (mounted.current) setState({ kind: "pending" });
    const timer = setTimeout(() => {
      if (mounted.current && attempt.current === current) setState({ kind: "timed_out" });
    }, CHAT_START_TIMEOUT_MS);
    let outcome: ChatLaunchResult;
    try {
      outcome = await launchChatConversation(
        {
          projectId,
          moduleId,
          prompt: request.prompt,
          ...(request.provider ? { provider: request.provider } : {}),
        },
        request.hostReady,
      );
    } catch (error) {
      outcome = {
        kind: "refused",
        refusal: { message: launchFailureMessage(error), offerTerminal: true },
      };
    } finally {
      clearTimeout(timer);
    }
    if (!mounted.current) {
      if (outcome.kind === "refused") notifyConversationLaunchFailure(outcome.refusal.message);
      return;
    }
    if (attempt.current !== current) return;
    if (outcome.kind === "launched") {
      setState(IDLE);
      launched.current();
      return;
    }
    setState({ kind: "refused", refusal: outcome.refusal });
  }

  return {
    state,
    inFlight: state.kind === "pending" || state.kind === "timed_out",
    start: (request) => {
      if (state.kind === "pending" || state.kind === "timed_out") return;
      withSelectedModuleFolder((projectId, moduleId) => {
        void run(projectId, moduleId, request);
      });
    },
    dismiss: () => {
      if (state.kind === "refused") setState(IDLE);
    },
  };
}
