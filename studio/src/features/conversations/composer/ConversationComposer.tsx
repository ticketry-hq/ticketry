import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent,
} from "react";
import {
  isTerminalProvider,
  resolveRunHost,
  type TerminalProvider,
} from "../../agents/terminal";
import { chatAvailable, useChatHostStatus } from "../../agent-chat";
import { useInstantLaunchSettingQuery } from "../../settings";
import { startInstantChangeFlow } from "../../studio/modals/PlanFeature";
import { providerListPlaceholder, useActivatedProviders } from "../../workflows";
import { ComposerHostSelect, type ComposerHostChoice } from "./ComposerHostSelect";
import { ComposerLaunchNotice } from "./ComposerLaunchNotice";
import { useConversationComposerStore } from "./conversationComposerStore";
import { useComposerChatLaunch } from "./useComposerChatLaunch";

const DEFAULT_PROVIDER = "";

function providerLabel(provider: string): string {
  return provider.charAt(0).toUpperCase() + provider.slice(1);
}

/** Whatever had focus when the composer opened, if it can take it back. */
function openerElement(): HTMLElement | null {
  const active = typeof document === "undefined" ? null : document.activeElement;
  return active instanceof HTMLElement && active !== document.body ? active : null;
}

/** Inline "start a conversation with this prompt" field under Conversations. */
export function ConversationComposer() {
  const closeComposer = useConversationComposerStore((s) => s.closeComposer);
  const [draft, setDraft] = useState(
    () => useConversationComposerStore.getState().draft,
  );
  const [provider, setProvider] = useState<TerminalProvider | "">(DEFAULT_PROVIDER);
  const presetHost = useConversationComposerStore((s) => s.presetHost);
  const [hostChoice, setHostChoice] = useState<ComposerHostChoice>(
    () => presetHost ?? "default",
  );
  // An entry that resolved Chat while the composer was already open presets it too.
  useEffect(() => {
    if (presetHost) setHostChoice(presetHost);
  }, [presetHost]);
  const [opener] = useState(openerElement);
  const offerChat = chatAvailable();
  const setting = useInstantLaunchSettingQuery();
  const hostState = useChatHostStatus().state;
  const activated = useActivatedProviders();
  const providers = [...activated.slugs].filter(isTerminalProvider);
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const draftRef = useRef(draft);
  const prompt = draft.trim();
  // A failed settings read leaves the default a terminal, as the server would.
  const defaultHost = setting.data?.defaultHost ?? (setting.error ? "terminal" : undefined);
  const host = resolveRunHost(
    hostChoice === "default" ? null : hostChoice,
    defaultHost,
    offerChat,
  );
  // "unknown" is the chat host not yet heard from: the server decides.
  const chatUnavailable = hostState !== "ready" && hostState !== "unknown";

  function finishLaunch(): void {
    draftRef.current = "";
    closeComposer();
  }
  const chat = useComposerChatLaunch(finishLaunch);
  const pending = chat.state.kind === "pending";
  const inFlight = chat.inFlight;

  useEffect(() => {
    inputRef.current?.focus({ preventScroll: true });
    // Closing keeps the typed prompt for the next open instead of losing it.
    return () => useConversationComposerStore.getState().setDraft(draftRef.current);
  }, []);

  useLayoutEffect(() => {
    draftRef.current = draft;
    const input = inputRef.current;
    if (!input) return;
    input.style.height = "auto";
    input.style.height = `${input.scrollHeight}px`;
  }, [draft]);

  function startInTerminal(): void {
    if (!prompt) return;
    finishLaunch();
    startInstantChangeFlow({
      prompt,
      provider: provider || undefined,
      host: "terminal",
    });
  }

  function start(): void {
    if (!prompt || inFlight) return;
    if (host === "terminal") {
      startInTerminal();
      return;
    }
    chat.start({
      prompt,
      provider: provider || undefined,
      hostReady: !chatUnavailable,
    });
  }

  function close(): void {
    closeComposer();
    if (opener?.isConnected) opener.focus({ preventScroll: true });
  }

  function handleKeyDown(event: KeyboardEvent<HTMLElement>): void {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      close();
      return;
    }
    if (
      event.key === "Enter" &&
      (event.metaKey || event.ctrlKey) &&
      !event.nativeEvent.isComposing
    ) {
      event.preventDefault();
      event.stopPropagation();
      start();
      return;
    }
    // Arrows and plain Enter edit the prompt; the tree must not claim them.
    if (event.key.startsWith("Arrow") || event.key === "Enter") {
      event.stopPropagation();
    }
  }

  return (
    <li
      role="none"
      data-conversation-composer
      onKeyDown={handleKeyDown}
      className="my-1 ml-5 mr-1 border border-focus-accent bg-pane-bg shadow-[0_0_0_2px_rgba(122,162,247,0.25)]"
    >
      <textarea
        ref={inputRef}
        aria-label="First message for the new conversation"
        rows={2}
        value={draft}
        readOnly={pending}
        placeholder="Ask anything. The agent runs in this module's folder…"
        onChange={(event) => {
          setDraft(event.target.value);
          chat.dismiss();
        }}
        className="block min-h-12 w-full resize-none overflow-hidden bg-transparent px-2 py-1 text-sm leading-5 text-text-primary caret-focus-accent outline-none placeholder:text-text-muted"
      />
      <ComposerLaunchNotice launch={chat.state} onStartInTerminal={startInTerminal} />
      <div className="flex flex-wrap items-center gap-2 px-2 pb-1.5">
        <select
          aria-label="Agent for the new conversation"
          value={provider}
          disabled={inFlight}
          onChange={(event) =>
            setProvider(event.target.value as TerminalProvider | "")
          }
          className="border border-pane-border bg-pane-bg px-1 text-xs text-text-secondary outline-none hover:border-focus-accent focus-visible:border-focus-accent"
        >
          <option value={DEFAULT_PROVIDER}>Default agent</option>
          {providers.map((slug) => (
            <option key={slug} value={slug}>
              {providerLabel(slug)}
            </option>
          ))}
        </select>
        {offerChat ? (
          <ComposerHostSelect
            choice={hostChoice}
            onChange={(choice) => {
              setHostChoice(choice);
              chat.dismiss();
            }}
            defaultHost={defaultHost}
            chatUnavailable={chatUnavailable}
            busy={inFlight}
          />
        ) : null}
        {providers.length === 0 ? (
          <span className="min-w-0 truncate text-xs text-text-muted" title={providerListPlaceholder(activated)}>
            {providerListPlaceholder(activated)}
          </span>
        ) : null}
        <span className="ml-auto shrink-0 whitespace-nowrap font-mono text-xs text-text-muted">
          ⌘↵ start · Esc close
        </span>
        <button
          type="button"
          // In flight, Start keeps the keyboard (aria-disabled, not disabled):
          // a disabled button would drop focus to the page.
          disabled={!prompt}
          aria-disabled={inFlight || undefined}
          aria-busy={inFlight || undefined}
          title={inFlight ? undefined : prompt ? undefined : "Type a message to start"}
          onClick={start}
          className="border border-focus-accent px-2 text-xs text-focus-accent hover:bg-pane-title disabled:cursor-not-allowed disabled:border-pane-border disabled:text-text-muted disabled:hover:bg-transparent aria-disabled:cursor-not-allowed aria-disabled:border-pane-border aria-disabled:text-text-muted aria-disabled:hover:bg-transparent"
        >
          {pending ? "Starting…" : "Start"}
        </button>
      </div>
    </li>
  );
}
