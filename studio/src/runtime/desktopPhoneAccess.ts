import { CHAT_NOT_BUILT } from "./desktopAgentChat";
import type { DesktopInvoke, DesktopRuntimeListen } from "./desktopRuntime";
import {
  PhoneAccessFailure,
  parsePhoneConnectStatusEvent,
  parsePhoneOverview,
  parsePhonePairingCheck,
  parsePhonePairingView,
  parsePhoneRevokeResult,
  type PhoneAccessRuntime,
  type PhoneConnectStatusEvent,
  type PhoneRoute,
} from "./phoneAccess";

/**
 * A refusal as a code. The desktop answers codes; the stub sentence of a
 * build without agent chat (unavailable.rs) becomes `chatNotBuilt`; anything
 * else passes through as given, so the page shows its unknown-code copy.
 * Never logs a payload.
 */
function failure(command: string, error: unknown): PhoneAccessFailure {
  if (error instanceof PhoneAccessFailure) return error;
  const text = typeof error === "string" ? error : error instanceof Error ? error.message : String(error);
  const code = text.includes(CHAT_NOT_BUILT) ? "chatNotBuilt" : text;
  console.warn(`[phone] ${command} refused: ${code}`);
  return new PhoneAccessFailure(code);
}

async function call<T>(
  invoke: DesktopInvoke,
  command: Parameters<DesktopInvoke>[0],
  args: Record<string, unknown> | undefined,
  parse: (value: unknown) => T,
): Promise<T> {
  let answer: unknown;
  try {
    answer = await invoke<unknown>(command, args);
  } catch (error) {
    throw failure(command, error);
  }
  return parse(answer);
}

/** The desktop's six phone commands (phone_* in ticketry-desktop's agent_chat). */
export function desktopPhoneAccess(
  invoke: DesktopInvoke,
  listen?: DesktopRuntimeListen,
): PhoneAccessRuntime {
  return Object.freeze({
    read: () => call(invoke, "phone_access_read", undefined, parsePhoneOverview),
    saveRoute: (route: PhoneRoute) =>
      call(invoke, "phone_access_save_route", { route }, parsePhoneOverview),
    createPairing: () => call(invoke, "phone_pairing_create", undefined, parsePhonePairingView),
    checkPairing: (id: string) =>
      call(invoke, "phone_pairing_check", { id }, parsePhonePairingCheck),
    withdrawPairing: (id: string) =>
      call(invoke, "phone_pairing_withdraw", { id }, () => undefined),
    revokeDevice: (sessionId: string) =>
      call(invoke, "phone_device_revoke", { sessionId }, parsePhoneRevokeResult),
    subscribeConnectStatus: async (listener: (status: PhoneConnectStatusEvent) => void) => {
      if (!listen) return () => {};
      return listen("phone-connect-status", (event) => {
        try {
          listener(parsePhoneConnectStatusEvent(event.payload));
        } catch {
          // A malformed event changes nothing; the next read corrects it.
        }
      });
    },
  });
}
