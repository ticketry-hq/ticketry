/**
 * The phone link in browser development, through the dev server's
 * `/phone-link` proxy. The app's Rust keeps the sign-in out of the page; a
 * browser has nowhere better than localStorage, so this never ships.
 */
import type { GraphQlTransportProxy } from "../../graphql-foundation/generated/taurpc";
import { encodeDocumentPath } from "../../runtime/documentAssetUrl";
import { readEventStream } from "../../runtime/eventStream";
import {
  PhoneLinkError,
  type PairedMac,
  type PhoneLink,
  type PhoneLinkErrorCode,
} from "./phoneLink";

const BASE = "/phone-link";
const PROTOCOL = "3";
/** What this page calls itself to the dev server, which signs its frames' reads (`vite.phoneFiles.ts`). */
const FILE_KEY = crypto.randomUUID();
const STORAGE_KEY = "ticketry.phone.browser-pairing:v1";

interface Pairing extends PairedMac {
  readonly token: string;
}

function readPairing(): Pairing | null {
  try {
    const saved = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "null") as Pairing | null;
    return saved && typeof saved.token === "string" ? saved : null;
  } catch {
    return null;
  }
}

function errorCode(status: number): PhoneLinkErrorCode {
  if (status === 401) return "removed";
  if (status === 403) return "code_refused";
  if (status === 426) return "needs_update";
  // The dev proxy answers 500 or 502 itself when nothing listens behind it.
  if (status === 500 || status === 502 || status === 504) return "unreachable";
  return "refused";
}

async function send(path: string, init: RequestInit): Promise<Response> {
  let response: Response;
  try {
    response = await fetch(`${BASE}${path}`, {
      ...init,
      headers: {
        "content-type": "application/json",
        "x-ticketry-phone-protocol": PROTOCOL,
        ...init.headers,
      },
    });
  } catch (error) {
    if (init.signal?.aborted) throw error;
    throw new PhoneLinkError("unreachable", "Your Mac did not answer.");
  }
  if (response.ok) return response;
  const body = await response.json().catch(() => null) as { code?: unknown; message?: unknown } | null;
  throw new PhoneLinkError(
    errorCode(response.status),
    typeof body?.message === "string" ? body.message : `The phone link answered ${response.status}.`,
    typeof body?.code === "string" ? body.code : null,
  );
}

function signedIn(path: string, init: RequestInit = {}): Promise<Response> {
  const pairing = readPairing();
  if (!pairing) return Promise.reject(new PhoneLinkError("removed", "This phone is not paired."));
  return send(path, {
    ...init,
    headers: {
      ...init.headers,
      authorization: `Bearer ${pairing.token}`,
      "x-ticketry-phone-file-key": FILE_KEY,
    },
  });
}

function graphQlProxy(streams: Map<string, AbortController>): GraphQlTransportProxy {
  return {
    graphql_execute: async (requestJson) =>
      (await signedIn("/graphql", { method: "POST", body: requestJson })).text(),
    graphql_subscribe: async (subscriptionId, requestJson, onEvent) => {
      const controller = new AbortController();
      streams.set(subscriptionId, controller);
      try {
        const response = await signedIn("/graphql/subscribe", {
          method: "POST",
          headers: { accept: "text/event-stream" },
          body: JSON.stringify({ subscriptionId, request: requestJson }),
          signal: controller.signal,
        });
        void readEventStream(response, onEvent, controller.signal)
          .catch(() => {})
          .finally(() => {
            streams.delete(subscriptionId);
            // However it ended, the caller has to know: a sleeping Mac sends
            // no last frame.
            if (!controller.signal.aborted) onEvent('{"type":"complete"}');
          });
        return '{"type":"accepted"}';
      } catch (error) {
        streams.delete(subscriptionId);
        throw error;
      }
    },
    graphql_unsubscribe: async (subscriptionId) => {
      const controller = streams.get(subscriptionId);
      streams.delete(subscriptionId);
      controller?.abort();
      return controller !== undefined;
    },
  };
}

export function createBrowserPhoneLink(): PhoneLink {
  const streams = new Map<string, AbortController>();
  return {
    async paired() {
      const pairing = readPairing();
      return pairing
        ? { address: pairing.address, macId: pairing.macId, macName: pairing.macName }
        : null;
    },
    async pair({ address, code, deviceName }) {
      const response = await send("/pair", {
        method: "POST",
        body: JSON.stringify({ code, deviceName }),
      });
      const { token, macId, macName } = await response.json() as Omit<Pairing, "address">;
      localStorage.setItem(STORAGE_KEY, JSON.stringify({ address, macId, macName, token }));
      return { address, macId, macName };
    },
    async forget() {
      for (const controller of streams.values()) controller.abort();
      streams.clear();
      localStorage.removeItem(STORAGE_KEY);
    },
    graphQl: graphQlProxy(streams),
    get: async (path) => (await signedIn(path)).json(),
    post: async (path, body) =>
      (await signedIn(path, { method: "POST", body: JSON.stringify(body) })).json(),
    documentUrl: (documentId, path) =>
      `/phone-files/${FILE_KEY}/${encodeURIComponent(documentId)}/${encodeDocumentPath(path)}`,
  };
}
