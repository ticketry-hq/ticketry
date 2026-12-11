import { createApolloStore } from "../../../shared/apollo/localState";
import { useClientStore } from "../../../state/clientStore";
import type { ChatLaunchRefusal, RunHost } from "../../agents/terminal";
import { CONVERSATIONS_SECTION_ID } from "../../work-items";

/** The composer's host choice: the saved default, or one host for this launch only. */
export type ComposerHostChoice = "default" | RunHost;

/** What a chat start in flight was asked for, so a reopened composer shows it. */
export interface HeldChatRequest {
  readonly hostChoice: ComposerHostChoice;
  readonly chatEnvironmentId?: string;
  readonly provider: string;
}

/**
 * The composer's chat start. Pending and Timed out are a request still open;
 * they outlive the composer, so closing and reopening it cannot send the
 * same prompt twice. Refused and Unconfirmed are settled answers shown in place.
 */
export type ComposerChatLaunch =
  | { readonly kind: "idle" }
  | { readonly kind: "pending"; readonly request: HeldChatRequest }
  | { readonly kind: "timed_out"; readonly request: HeldChatRequest }
  | { readonly kind: "refused"; readonly refusal: ChatLaunchRefusal }
  | { readonly kind: "unconfirmed"; readonly message: string };

export const IDLE_CHAT_LAUNCH: ComposerChatLaunch = { kind: "idle" };

/** The request a chat start still holds open, or null when none is. */
export function heldChatRequest(launch: ComposerChatLaunch): HeldChatRequest | null {
  return launch.kind === "pending" || launch.kind === "timed_out" ? launch.request : null;
}

interface ConversationComposerState {
  open: boolean;
  /** Kept across close so an accidental Escape never loses a typed prompt. */
  draft: string;
  /**
   * The host the composer opens with, for an entry that resolved Chat before
   * any prompt existed. `null` opens on Default. Never remembered past close.
   */
  presetHost: RunHost | null;
  chatLaunch: ComposerChatLaunch;
  /** Counts chat starts, so a late answer can tell whether it is still current. */
  chatLaunchAttempt: number;
  openComposer: (presetHost?: RunHost | null) => void;
  closeComposer: () => void;
  setDraft: (draft: string) => void;
}

/** Whether the Stories pane shows the inline "start with a prompt" composer. */
export const useConversationComposerStore = createApolloStore<ConversationComposerState>(
  "conversation-composer",
  (set) => ({
    open: false,
    draft: "",
    presetHost: null,
    chatLaunch: IDLE_CHAT_LAUNCH,
    chatLaunchAttempt: 0,
    openComposer: (presetHost = null) => set({ open: true, presetHost }),
    // A settled answer belongs to the composer that showed it; an open request stays.
    closeComposer: () =>
      set((state) => ({
        open: false,
        presetHost: null,
        chatLaunch: heldChatRequest(state.chatLaunch) ? state.chatLaunch : IDLE_CHAT_LAUNCH,
      })),
    setDraft: (draft) => set({ draft }),
  }),
);

/** Open the composer, expanding a collapsed Conversations section to show it. */
export function openConversationComposer(options: { host?: RunHost } = {}): void {
  const ui = useClientStore.getState();
  if (ui.collapsedStateIds.has(CONVERSATIONS_SECTION_ID)) {
    ui.toggleStateCollapsed(CONVERSATIONS_SECTION_ID);
  }
  useConversationComposerStore.getState().openComposer(options.host ?? null);
}
