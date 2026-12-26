import { useCallback, useEffect } from "react";

import { createApolloStore } from "../../../shared/apollo/localState";
import type { PhoneLink } from "../../link/phoneLink";
import { phoneLinkFailure } from "../../link/phoneLinkFailure";
import type { RunConversation, UnchangedConversation } from "../../link/runConversation";
import type { ChangeSignal } from "../live/changeSignal";
import type { Connection, Loaded } from "../phoneData";
import { createConversationPoller } from "./conversationPoller";
import { useThreadTitle } from "./useThreadTitle";

/** Enough to go back and forth between a few agents without waiting. */
const KEPT_CONVERSATIONS = 5;

interface HeldConversations {
  /** Oldest first. A failure is held only for a chat that was never read. */
  readonly held: readonly { readonly runId: string; readonly state: Loaded<RunConversation> }[];
}

const useHeldConversations = createApolloStore<HeldConversations>(
  "phone-conversations",
  () => ({ held: [] }),
);

const LOADING: Loaded<RunConversation> = { status: "loading" };
const OFFLINE: Loaded<RunConversation> = { status: "failed", message: "Your Mac is offline." };

function hold(runId: string, state: Loaded<RunConversation>): void {
  useHeldConversations.setState(({ held }) => ({
    held: [...held.filter((entry) => entry.runId !== runId), { runId, state }]
      .slice(-KEPT_CONVERSATIONS),
  }));
}

function heldState(held: HeldConversations["held"], runId: string | null) {
  return held.find((entry) => entry.runId === runId)?.state ?? LOADING;
}

function failureMessage(error: unknown): string {
  const failure = phoneLinkFailure(error);
  if (failure?.reason === "run_not_found") return "This agent has no chat on your Mac.";
  if (failure?.reason === "chat_host_unavailable") {
    return "Chat is not running on your Mac. Open Ticketry there and turn it on.";
  }
  return failure?.code === "unreachable"
    ? "Your Mac did not answer."
    : "Your Mac could not read this chat.";
}

/** One run's chat, followed while the screen is open, visible and connected. */
export function useConversation(
  link: PhoneLink,
  runChanges: ChangeSignal,
  runId: string | null,
  connection: Connection["state"],
): Loaded<RunConversation> {
  const live = connection === "live";
  useThreadTitle(runId, live);
  useEffect(() => {
    if (!runId || !live) return;
    const poller = createConversationPoller({
      read: (after) => link.get<RunConversation | UnchangedConversation>(
        `/runs/${runId}/conversation${after === null ? "" : `?after=${after}`}`,
      ),
      onConversation: (value) => hold(runId, { status: "ready", value }),
      onFailure(error) {
        const known = heldState(useHeldConversations.getState().held, runId);
        if (known.status !== "ready") {
          hold(runId, { status: "failed", message: failureMessage(error) });
        }
      },
    });
    poller.start();
    const unsubscribe = runChanges.on(runId, poller.refresh);
    return () => {
      unsubscribe();
      poller.stop();
    };
  }, [link, live, runChanges, runId]);

  const state = useHeldConversations(
    useCallback(({ held }) => heldState(held, runId), [runId]),
  );
  return state.status === "loading" && connection === "offline" ? OFFLINE : state;
}
