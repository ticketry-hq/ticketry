/**
 * The phone app's one way to reach a Mac: Ticketry's phone link.
 *
 * The page never sees the sign-in. In the app, Rust holds it and makes every
 * request; in browser development `browserPhoneLink` does the same through the
 * dev server's proxy. Everything above this file is identical on both.
 */
import type { GraphQlTransportProxy } from "../../graphql-foundation/generated/taurpc";

/** The phone link's fixed loopback port, or the Mac an iPhone was built for. */
export const PHONE_LINK_DEFAULT_ADDRESS =
  import.meta.env.VITE_PHONE_MAC_ADDRESS || "http://127.0.0.1:45210";

export interface PairedMac {
  readonly address: string;
  readonly macId: string;
  readonly macName: string;
}

export type PhoneLinkErrorCode =
  /** No answer: the Mac is asleep, or Ticketry or the phone link is off. */
  | "unreachable"
  /** The Mac no longer accepts this phone. */
  | "removed"
  /** The two sides speak different versions. */
  | "needs_update"
  /** Pairing: wrong, used or expired code. */
  | "code_refused"
  /** The Mac answered and said no; `reason` is its stable code. */
  | "refused";

export class PhoneLinkError extends Error {
  readonly name = "PhoneLinkError";

  constructor(
    readonly code: PhoneLinkErrorCode,
    message: string,
    readonly reason: string | null = null,
  ) {
    super(message);
  }
}

export interface PairRequest {
  readonly address: string;
  readonly code: string;
  readonly deviceName: string;
}

export interface PhoneLink {
  /** The Mac this phone is paired with, or null. */
  paired(): Promise<PairedMac | null>;
  pair(request: PairRequest): Promise<PairedMac>;
  /** Forgets the sign-in on this phone. */
  forget(): Promise<void>;
  /** GraphQL execute, subscribe and unsubscribe, as Studio's client expects. */
  readonly graphQl: GraphQlTransportProxy;
  /** A phone link call. Throws {@link PhoneLinkError}. */
  get<T>(path: `/runs/${string}`): Promise<T>;
  post<T>(path: `/runs/${string}` | `/worktrees/${string}`, body: unknown): Promise<T>;
  /**
   * Where a document, or a file beside it, is read. Good for a frame too: it
   * says nothing about the sign-in. The document `attachments` holds the
   * attachments, by their id.
   */
  documentUrl(documentId: string, path: string): string;
}
