import { PhoneLinkError, type PhoneLinkErrorCode } from "./phoneLink";

const CODES: ReadonlySet<string> = new Set<PhoneLinkErrorCode>([
  "unreachable",
  "removed",
  "needs_update",
  "code_refused",
  "refused",
]);

/**
 * The phone link failure inside `error`, or null when it is something else
 * (a GraphQL refusal, a bug). GraphQL calls hand the link's rejection back
 * wrapped or as the plain `{code, message, reason}` the app's Rust sends.
 */
export function phoneLinkFailure(error: unknown): PhoneLinkError | null {
  if (error instanceof PhoneLinkError) return error;
  if (!error || typeof error !== "object") return null;
  const { code, message, reason, cause } = error as {
    code?: unknown; message?: unknown; reason?: unknown; cause?: unknown;
  };
  if (typeof code === "string" && CODES.has(code)) {
    return new PhoneLinkError(
      code as PhoneLinkErrorCode,
      typeof message === "string" ? message : "",
      typeof reason === "string" ? reason : null,
    );
  }
  return cause === undefined || cause === error ? null : phoneLinkFailure(cause);
}
