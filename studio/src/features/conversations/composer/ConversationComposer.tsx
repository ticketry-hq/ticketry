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
import {
  chatAvailable,
  installBlocksChat,
  useChatHostInstall,
  useChatHostStatus,
  useChatOffered,
  useInstallFocus,
} from "../../agent-chat";
import { nameChatDevices, useChatDeviceChoices } from "../../agent-chat/server-mode/useChatDeviceChoices";
import { ComposerChatDevice } from "./ComposerChatDevice";
import { useInstantLaunchSettingQuery } from "../../settings";
import { startInstantChangeFlow } from "../../studio/modals/PlanFeature";
import { providerListPlaceholder, useActivatedProviders } from "../../workflows";
import { ComposerHostSelect } from "./ComposerHostSelect";
import { ComposerLaunchNotice } from "./ComposerLaunchNotice";
import {
  heldChatRequest,
  useConversationComposerStore,
  type ComposerHostChoice,
} from "./conversationComposerStore";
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
  // Reopened while a chat start is still open: show what that start was asked for.
  const [held] = useState(() => heldChatRequest(useConversationComposerStore.getState().chatLaunch));
  const [provider, setProvider] = useState<TerminalProvider | "">(
    () => (held?.provider ?? DEFAULT_PROVIDER) as TerminalProvider | "",
  );
  const presetHost = useConversationComposerStore((s) => s.presetHost);
  const [hostChoice, setHostChoice] = useState<ComposerHostChoice>(
    () => held?.hostChoice ?? presetHost ?? "default",
  );
  // An entry that resolved Chat while the composer was already open presets it too.
  useEffect(() => {
    if (presetHost) setHostChoice(presetHost);
  }, [presetHost]);
  const [opener] = useState(openerElement);
  // Chat is offered once this Mac is known to run it (D-46): never before macOS 14.
  const legacyChatOffered = useChatOffered();
  const install = useChatHostInstall();
  const deviceChoices = useChatDeviceChoices();
  const chatDevices = install?.state !== "unsupported" ? deviceChoices : null;
  const [chatEnvironmentId, setChatEnvironmentId] = useState(held?.chatEnvironmentId ?? "");
  const offerChat = legacyChatOffered || chatDevices !== null || chatEnvironmentId !== "";
  const selectedChatDevice = chatEnvironmentId
    ? chatDevices?.options.find((option) => option.environmentId === chatEnvironmentId)
    : chatDevices?.defaultDevice;
  const selectedDeviceRefusal = chatDevices
    ? selectedChatDevice?.unavailable
      ? `${selectedChatDevice.label}: ${selectedChatDevice.unavailable}`
      : selectedChatDevice ? null : "The selected chat device is unavailable."
    : chatEnvironmentId ? "The selected chat device is unavailable." : null;
  const setting = useInstantLaunchSettingQuery();
  const hostStatus = useChatHostStatus();
  const hostState = hostStatus.state;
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
  // "unknown" is the chat host not yet heard from: the server decides. Any
  // install state but installed, external and attached refuses Chat (D-43).
  const chatUnavailable = chatDevices || chatEnvironmentId
    ? selectedDeviceRefusal !== null
    : installBlocksChat(install) || (hostState !== "ready" && hostState !== "unknown");
  // Whether Chat is offered is not known until the install status is read:
  // Start waits only when the host would otherwise be Chat.
  // An unread saved default may be Chat, so it counts as Chat until read.
  const wouldChat = hostChoice === "t3_thread"
    || (hostChoice === "default" && (defaultHost === undefined || defaultHost === "t3_thread"));
  const offerUnread = chatAvailable() && !offerChat && install === null && wouldChat;
  // Default cannot be resolved until the saved setting is read: Start waits
  // rather than quietly running a terminal when the saved default is Chat.
  const defaultUnread =
    offerUnread || (offerChat && hostChoice === "default" && defaultHost === undefined);

  function finishLaunch(): void {
    draftRef.current = "";
    useConversationComposerStore.getState().setDraft("");
    closeComposer();
  }
  const chat = useComposerChatLaunch(finishLaunch);
  // The install note's button goes away when its install starts: the
  // keyboard waits in the prompt, then moves on to Retry if the install fails.
  const root = useRef<HTMLLIElement>(null);
  const installFocus = useInstallFocus({
    stateKey: install?.state ?? null,
    fallback: () => inputRef.current,
    main: () => root.current?.querySelector<HTMLElement>('[data-testid="chat-host-install-note"] button') ?? null,
  });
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
    if (!prompt || inFlight || defaultUnread) return;
    if (host === "terminal") {
      startInTerminal();
      return;
    }
    chat.start({
      prompt,
      provider,
      hostChoice,
      hostReady: !chatUnavailable,
      ...(chatEnvironmentId ? { chatEnvironmentId } : {}),
      ...(selectedDeviceRefusal ? { deviceRefusal: selectedDeviceRefusal } : {}),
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
      ref={root}
      role="none"
      data-conversation-composer
      onKeyDown={(event) => {
        installFocus.onKeyDown();
        handleKeyDown(event);
      }}
      onFocus={installFocus.onFocus}
      onBlur={installFocus.onBlur}
      className="my-1 ml-5 mr-1 border border-focus-accent bg-pane-bg shadow-[0_0_0_2px_rgba(122,162,247,0.25)]"
    >
      <textarea
        ref={inputRef}
        aria-label="First message for the new conversation"
        rows={2}
        value={draft}
        // Frozen for the whole open request: it is the text being sent, and
        // nothing could send an edit until the request settles.
        readOnly={inFlight}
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
          // aria-disabled, not disabled: Cmd+Enter from here must not drop
          // focus to the page. A change while busy is ignored.
          aria-disabled={inFlight || undefined}
          onChange={(event) => {
            if (inFlight) return;
            setProvider(event.target.value as TerminalProvider | "");
          }}
          className="border border-pane-border bg-pane-bg px-1 text-xs text-text-secondary outline-none hover:border-focus-accent focus-visible:border-focus-accent aria-disabled:cursor-not-allowed aria-disabled:opacity-50"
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
            chatUnavailable={!chatDevices && chatUnavailable}
            install={install}
            host={hostStatus}
            busy={inFlight}
          />
        ) : null}
        {host === "t3_thread" && chatDevices && (chatEnvironmentId || nameChatDevices(chatDevices)) ? (
          <ComposerChatDevice
            devices={chatDevices}
            value={chatEnvironmentId}
            onChange={(value) => {
              setChatEnvironmentId(value);
              chat.dismiss();
            }}
            busy={inFlight}
            unavailable={selectedDeviceRefusal}
          />
        ) : host === "t3_thread" && chatDevices && selectedDeviceRefusal ? (
          <span role="status" className="text-xs text-lifecycle-attention">{selectedDeviceRefusal}</span>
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
          aria-disabled={inFlight || defaultUnread || undefined}
          aria-busy={inFlight || defaultUnread || undefined}
          title={
            inFlight
              ? undefined
              : !prompt
                ? "Type a message to start"
                : offerUnread
                  ? "Checking the chat host…"
                  : defaultUnread
                  ? "Reading the default host…"
                  : undefined
          }
          onClick={start}
          className="border border-focus-accent px-2 text-xs text-focus-accent hover:bg-pane-title disabled:cursor-not-allowed disabled:border-pane-border disabled:text-text-muted disabled:hover:bg-transparent aria-disabled:cursor-not-allowed aria-disabled:border-pane-border aria-disabled:text-text-muted aria-disabled:hover:bg-transparent"
        >
          {pending ? "Starting…" : "Start"}
        </button>
      </div>
    </li>
  );
}
