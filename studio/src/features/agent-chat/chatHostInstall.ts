import { useEffect } from "react";
import { studioRuntime } from "../../runtime";
import type {
  ChatHostInstallRefusal,
  ChatHostInstallStatus,
} from "../../runtime/chatHostInstallPayload";
import type { ChatHostInstallRuntime } from "../../runtime/contract";
import { createApolloStore } from "../../shared/apollo/localState";
import { chatAvailable } from "./chatTabGate";

/**
 * The pinned chat host's install status (D-43), a client-only Apollo row fed
 * by the runtime, like the host status. `status` stays null until the first
 * value is read or heard: before then Chat is not offered (D-46).
 */
interface ChatHostInstallState {
  readonly status: ChatHostInstallStatus | null;
}

export const chatHostInstallStore = createApolloStore<ChatHostInstallState>(
  "chat-host-install",
  () => ({ status: null }),
);

/**
 * While the row reads `checking`, read again this often. A launch that ends
 * up refused (unsupported, external, notOwned) never emits an event, so a
 * page that read before startup decided would otherwise wait forever.
 */
export const CHECKING_REREAD_MS = 1500;
/** At most this many re-reads (one minute), then the row stays as it is. */
export const CHECKING_REREADS = 40;

let listening = false;
/** Counts every status written, so a late read never overwrites a newer event. */
let revision = 0;
let rereadTimer: ReturnType<typeof setTimeout> | null = null;
let rereads = 0;

/** The desktop's install commands; the browser runtime has none. */
export function chatHostInstallRuntime(): ChatHostInstallRuntime | null {
  if (!chatAvailable()) return null;
  return studioRuntime().agentChat?.install ?? null;
}

function clearReread(): void {
  if (rereadTimer !== null) clearTimeout(rereadTimer);
  rereadTimer = null;
}

function scheduleReread(runtime: ChatHostInstallRuntime): void {
  if (rereadTimer !== null || rereads >= CHECKING_REREADS) return;
  rereadTimer = setTimeout(() => {
    rereadTimer = null;
    rereads += 1;
    void read(runtime);
  }, CHECKING_REREAD_MS);
}

function publish(status: ChatHostInstallStatus, runtime: ChatHostInstallRuntime): void {
  revision += 1;
  chatHostInstallStore.setState({ status });
  if (status.state === "checking") scheduleReread(runtime);
  else clearReread();
}

/** Reads the status; an event heard meanwhile wins. A failed read is retried while checking. */
async function read(runtime: ChatHostInstallRuntime): Promise<void> {
  const before = revision;
  try {
    const status = await runtime.status();
    if (revision === before) publish(status, runtime);
  } catch (error) {
    console.warn("[chat-host-install] status read failed", error);
    const current = chatHostInstallStore.getState().status;
    if (current === null || current.state === "checking") scheduleReread(runtime);
  }
}

/**
 * Starts listening once per page, then reads the status explicitly: the
 * subscription's own first read may fail silently, so it is never relied on.
 */
export function startChatHostInstall(): void {
  if (listening) return;
  const runtime = chatHostInstallRuntime();
  if (!runtime) return;
  listening = true;
  void runtime
    .subscribe((status) => publish(status, runtime))
    .catch((error: unknown) => {
      console.warn("[chat-host-install] status events unavailable", error);
    })
    .then(() => read(runtime));
}

/** The install status; null until read, and always null without an install runtime. */
export function useChatHostInstall(): ChatHostInstallStatus | null {
  useEffect(startChatHostInstall, []);
  return chatHostInstallStore((state) => state.status);
}

/** The status now, starting the listener if needed. */
export function currentChatHostInstall(): ChatHostInstallStatus | null {
  startChatHostInstall();
  return chatHostInstallStore.getState().status;
}

/**
 * Whether Chat is offered (D-46): a build with chat and, where the runtime
 * installs a chat host, a status has been read and this Mac is supported.
 */
function offered(status: ChatHostInstallStatus | null): boolean {
  if (!chatAvailable()) return false;
  if (!chatHostInstallRuntime()) return true;
  return status !== null && status.state !== "unsupported";
}

export function useChatOffered(): boolean {
  return offered(useChatHostInstall());
}

/** The same rule for non-hook callers; waits for the first status when none is known. */
export async function readChatOffered(): Promise<boolean> {
  const runtime = chatHostInstallRuntime();
  if (!runtime) return chatAvailable();
  const known = currentChatHostInstall();
  if (known) return offered(known);
  const before = revision;
  try {
    const status = await runtime.status();
    if (revision === before) publish(status, runtime);
    return offered(chatHostInstallStore.getState().status);
  } catch (error) {
    console.warn("[chat-host-install] status read failed", error);
    return false;
  }
}

/**
 * True where the install, not the host, decides what chat surfaces show:
 * every state but installed and external (D-43). Unsupported hides chat.
 */
export function installBlocksChat(status: ChatHostInstallStatus | null): status is ChatHostInstallStatus {
  return status !== null && status.state !== "installed" && status.state !== "external";
}

export type ChatHostInstallCommand = "install" | "cancel" | "installFromFile" | "reinstall";

/** A desktop refusal, or `commandFailed`: the command itself was rejected (this page's own). */
export type ChatHostInstallCommandRefusal = ChatHostInstallRefusal | "commandFailed";

/**
 * Runs one install command. The state is left to the events; the answer's
 * refusal (unsupported, external, notOwned, busy) is returned for the
 * control that asked, and a rejected command reads as `commandFailed`.
 */
export async function runChatHostInstallCommand(
  command: ChatHostInstallCommand,
): Promise<ChatHostInstallCommandRefusal | null> {
  const runtime = chatHostInstallRuntime();
  if (!runtime) return "unsupported";
  try {
    const answer = await runtime[command]();
    return answer.kind === "refused" ? answer.refusal : null;
  } catch (error) {
    console.warn(`[chat-host-install] ${command} failed`, error);
    return "commandFailed";
  }
}

/** Test seam: forget the listener, the re-reads and the status. */
export function resetChatHostInstallForTests(): void {
  listening = false;
  revision = 0;
  rereads = 0;
  clearReread();
  chatHostInstallStore.setState({ status: null });
}
