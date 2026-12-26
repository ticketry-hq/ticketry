import type { DesktopInvoke } from "./desktopRuntime";
import {
  parsePhoneLinkCode,
  parsePhoneLinkStatus,
  type PhoneLinkRuntime,
} from "./phoneLinkSettings";

/** A refusal as a sentence: the desktop answers text, or `{code, message}`. */
function failure(error: unknown): Error {
  if (error instanceof Error) return error;
  if (typeof error === "string") return new Error(error);
  const message = (error as { message?: unknown } | null)?.message;
  return new Error(typeof message === "string" && message ? message : "Ticketry refused this.");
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
    throw failure(error);
  }
  return parse(answer);
}

/** The desktop's four phone link commands. The code they answer is never logged. */
export function desktopPhoneLink(invoke: DesktopInvoke): PhoneLinkRuntime {
  return Object.freeze({
    status: () => call(invoke, "phone_link_status", undefined, parsePhoneLinkStatus),
    setEnabled: (enabled: boolean) =>
      call(invoke, "phone_link_set_enabled", { enabled }, parsePhoneLinkStatus),
    createCode: () => call(invoke, "phone_link_create_code", undefined, parsePhoneLinkCode),
    removeDevice: (deviceId: string) =>
      call(invoke, "phone_link_remove_device", { deviceId }, parsePhoneLinkStatus),
  });
}
