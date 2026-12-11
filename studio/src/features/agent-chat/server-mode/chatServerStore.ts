import { useEffect } from "react";
import { studioRuntime } from "../../../runtime";
import type {
  ChatServerAnswer,
  ChatServerMode,
  ChatServerRefusal,
  ChatServerState,
} from "../../../runtime/chatServerPayload";
import type { ChatServerRuntime } from "../../../runtime/contract";
import { createApolloStore } from "../../../shared/apollo/localState";
import { chatAvailable } from "../chatTabGate";
import { SERVER_COPY } from "./chatServerCopy";

/**
 * The chat-server choice as one client-only Apollo row, read from the
 * desktop's `agent_chat_server_*` commands. It never holds a pairing link:
 * the link lives only in the connect form's field until Connect sends it.
 */
export interface ChatServerStoreState {
  /** The last state read or answered; null until one is. */
  readonly answer: ChatServerState | null;
  /** The last read's refusal, cleared by the next state. */
  readonly readRefusal: ChatServerRefusal | null;
  readonly reading: boolean;
  /** The after-Disconnect sentence, until the next action. */
  readonly notice: string | null;
}

const INITIAL: ChatServerStoreState = { answer: null, readRefusal: null, reading: false, notice: null };

export const chatServerStore = createApolloStore<ChatServerStoreState>("chat-server", () => INITIAL);

/** While the desktop answers `notStarted`, read again this often, at most this many times. */
export const NOT_STARTED_REREAD_MS = 1500;
export const NOT_STARTED_REREADS = 40;

const COMMAND_FAILED: ChatServerRefusal = Object.freeze({ refused: "storage", message: SERVER_COPY.commandFailed });

/** Counts reads and actions, so a late read never overwrites a newer answer. */
let revision = 0;
let rereadTimer: ReturnType<typeof setTimeout> | null = null;
let rereads = 0;

/** The desktop's chat-server commands; null in browser development. */
export function chatServerRuntime(): ChatServerRuntime | null {
  return chatAvailable() ? (studioRuntime().agentChat?.server ?? null) : null;
}

function isRefusal(answer: unknown): answer is ChatServerRefusal {
  return typeof answer === "object" && answer !== null && "refused" in answer;
}

function clearReread(): void {
  if (rereadTimer !== null) clearTimeout(rereadTimer);
  rereadTimer = null;
}

function scheduleReread(): void {
  if (rereadTimer !== null || rereads >= NOT_STARTED_REREADS) return;
  rereadTimer = setTimeout(() => {
    rereadTimer = null;
    rereads += 1;
    void loadChatServer();
  }, NOT_STARTED_REREAD_MS);
}

async function ask<T>(command: () => Promise<T>): Promise<T | ChatServerRefusal> {
  try {
    return await command();
  } catch {
    console.warn("[chat-server] a command failed");
    return COMMAND_FAILED;
  }
}

function publish(answer: ChatServerAnswer): void {
  if (isRefusal(answer)) {
    chatServerStore.setState({ readRefusal: answer, reading: false });
    if (answer.refused === "notStarted") scheduleReread();
    return;
  }
  clearReread();
  chatServerStore.setState({ answer, readRefusal: null, reading: false });
}

/** Reads the state (the desktop polls the server first). */
export async function loadChatServer(): Promise<void> {
  const runtime = chatServerRuntime();
  if (!runtime) return;
  const started = ++revision;
  chatServerStore.setState({ reading: true });
  const answer = await ask(() => runtime.read());
  if (started === revision) publish(answer);
}

/**
 * Runs one action, keeps the state it answers, then reads again. Returns
 * the refusal for the control that asked, or null.
 */
async function act<T extends object>(
  command: (runtime: ChatServerRuntime) => Promise<T | ChatServerRefusal>,
  stateOf: (answer: T) => ChatServerState,
): Promise<{ refusal: ChatServerRefusal } | { done: T }> {
  const runtime = chatServerRuntime();
  if (!runtime) return { refusal: { refused: "unsupported" } };
  const started = ++revision;
  chatServerStore.setState({ notice: null });
  const answer = await ask(() => command(runtime));
  if (started === revision && !isRefusal(answer)) {
    chatServerStore.setState({ answer: stateOf(answer as T), readRefusal: null });
  }
  void loadChatServer();
  return isRefusal(answer) ? { refusal: answer } : { done: answer as T };
}

/** Signs in with a pasted pairing link. The link is passed through, never kept. */
export async function connectChatServer(link: string): Promise<ChatServerRefusal | null> {
  const outcome = await act((runtime) => runtime.connect(link), (state: ChatServerState) => state);
  return "refusal" in outcome ? outcome.refusal : null;
}

/** Saves the default device on the Mac. Older runtimes apply it at restart. */
export async function setChatServerMode(mode: ChatServerMode, environmentId?: string): Promise<ChatServerRefusal | null> {
  const outcome = await act((runtime) => environmentId ? runtime.setMode(mode, environmentId) : runtime.setMode(mode), (state: ChatServerState) => state);
  return "refusal" in outcome ? outcome.refusal : null;
}

/** Forgets the saved sign-in; the after-Disconnect sentence says what is left to do in T3 Code. */
export async function disconnectChatServer(environmentId?: string): Promise<ChatServerRefusal | null> {
  const outcome = await act((runtime) => environmentId ? runtime.disconnect(environmentId) : runtime.disconnect(), (done) => done.server);
  if ("refusal" in outcome) return outcome.refusal;
  chatServerStore.setState({
    notice: outcome.done.removedRunServers ? SERVER_COPY.disconnectedTidied : SERVER_COPY.disconnectedUntidied,
  });
  return null;
}

/**
 * Check again: asks the chat host to come up (an attached launch polls
 * once and never restarts anything), then reads. Never writes the shared
 * host status, which every chat surface reads.
 */
export async function checkChatServerAgain(): Promise<void> {
  try {
    await studioRuntime().agentChat?.restartHost();
  } catch {
    console.warn("[chat-server] check again was refused");
  }
  await loadChatServer();
}

/** Poll one specific device and report a refusal at its row. */
export async function checkChatDevice(environmentId?: string): Promise<ChatServerRefusal | null> {
  const outcome = await act(
    (runtime) => runtime.check?.(environmentId) ?? runtime.read(),
    (state: ChatServerState) => state,
  );
  return "refusal" in outcome ? outcome.refusal : null;
}

let deviceReaders = 0;
let stopDeviceFeed: (() => void) | undefined;

function observeChatDevices(): () => void {
  if (deviceReaders++ === 0) {
    let disposed = false;
    let release: (() => void) | undefined;
    const reread = () => {
      if (!disposed) void loadChatServer();
    };
    reread();
    void chatServerRuntime()?.subscribeDevices?.(reread).then((unlisten) => {
      if (disposed) unlisten();
      else {
        release = unlisten;
        reread();
      }
    }, () => {});
    stopDeviceFeed = () => {
      disposed = true;
      release?.();
    };
  }
  return () => {
    if (--deviceReaders === 0) {
      stopDeviceFeed?.();
      stopDeviceFeed = undefined;
    }
  };
}

/** Observe the one Apollo row from Settings, the composer, and the launch menu. */
export function useChatServer(): ChatServerStoreState {
  useEffect(observeChatDevices, []);
  const answer = chatServerStore((state) => state.answer);
  const readRefusal = chatServerStore((state) => state.readRefusal);
  const reading = chatServerStore((state) => state.reading);
  const notice = chatServerStore((state) => state.notice);
  return { answer, readRefusal, reading, notice };
}

/** Observe native device state without subscribing to Settings control status. */
export function useChatServerAnswer(): ChatServerState | null {
  useEffect(observeChatDevices, []);
  return chatServerStore((state) => state.answer);
}

/** This launch's mode once read; null before, or without the desktop's commands. */
export function useChatServerLaunchMode(): ChatServerMode | null {
  return chatServerStore((state) => state.answer?.environments ? null : state.answer?.launchMode ?? null);
}

/**
 * True while a chat-server switch waits for a restart: the saved mode
 * differs from this launch's and no environment setting decided the launch
 * mode. The desktop refuses every Chat launch then (plan D17); it raises
 * that flag only through `setMode`, whose answer this row holds.
 */
export function chatServerSwitchPendingNow(): boolean {
  const answer = chatServerStore.getState().answer;
  return answer !== null && !answer.environments && answer.overriddenBy === null && answer.savedMode !== answer.launchMode;
}

/** Test seam: forget the state, the re-reads and the revision. */
export function resetChatServerForTests(): void {
  revision = 0;
  rereads = 0;
  clearReread();
  chatServerStore.setState(INITIAL);
}
