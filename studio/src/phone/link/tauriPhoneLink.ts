/**
 * The phone link inside the app: every call is a command of the app's Rust,
 * which holds the sign-in (`crates/app/ticketry-phone`).
 */
import { desktopDocumentUrl } from "../../runtime/documentAssetUrl";
import { PhoneLinkError, type PairedMac, type PhoneLink } from "./phoneLink";
import { phoneLinkFailure } from "./phoneLinkFailure";

export type PhoneInvoke = <T>(command: string, args?: Record<string, unknown>) => Promise<T>;

/** Makes the channel Rust sends a subscription's frames through. */
export type CreateFrameChannel = (onFrame: (frame: string) => void) => unknown;

export function createTauriPhoneLink(
  invoke: PhoneInvoke,
  createChannel: CreateFrameChannel,
): PhoneLink {
  // Tauri rejects with the plain object Rust returned, or with a string when
  // the command itself could not run.
  const call: PhoneInvoke = async (command, args) => {
    try {
      return await invoke(command, args);
    } catch (error) {
      throw phoneLinkFailure(error)
        ?? new PhoneLinkError("refused", error instanceof Error ? error.message : String(error));
    }
  };
  return {
    paired: () => call<PairedMac | null>("phone_paired"),
    pair: ({ address, code, deviceName }) =>
      call<PairedMac>("phone_pair", { address, code, deviceName }),
    forget: () => call<void>("phone_forget"),
    graphQl: {
      graphql_execute: (request) => call<string>("phone_graphql_execute", { request }),
      graphql_subscribe: (subscriptionId, request, onEvent) =>
        call<string>("phone_graphql_subscribe", {
          subscriptionId,
          request,
          onFrame: createChannel(onEvent),
        }),
      graphql_unsubscribe: (subscriptionId) =>
        call<boolean>("phone_graphql_unsubscribe", { subscriptionId }),
    },
    get: (path) => call("phone_call", { method: "GET", path }),
    post: (path, body) => call("phone_call", { method: "POST", path, body }),
    // The app serves the same scheme as the Mac's own window.
    documentUrl: (documentId, path) => desktopDocumentUrl(documentId, path),
  };
}
