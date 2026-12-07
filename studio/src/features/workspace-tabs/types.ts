export type WorkspaceTabIdentity =
  | { kind: "details" }
  | { kind: "changes" }
  | { kind: "doc"; id: string }
  | { kind: "terminal"; id: string }
  /** Presentation-only chat tab keyed by agent run; never persisted. */
  | { kind: "chat"; id: string };

export interface WorkspaceTabOrder {
  readonly order: readonly WorkspaceTabIdentity[];
}

function parseIdentity(value: unknown): WorkspaceTabIdentity | null {
  if (!value || typeof value !== "object") return null;
  const candidate = value as { kind?: unknown; id?: unknown };
  if (candidate.kind === "details") {
    return candidate.id === undefined ? { kind: "details" } : null;
  }
  if (
    (candidate.kind === "doc" || candidate.kind === "terminal") &&
    typeof candidate.id === "string" &&
    candidate.id.length > 0
  ) {
    return { kind: candidate.kind, id: candidate.id };
  }
  return null;
}

/**
 * Identities that are never saved: the retired task-local Changes tab and the
 * chat tab. One leaked into the stored order is dropped rather than wiping the
 * whole order.
 */
function isPresentationOnlyIdentity(value: unknown): boolean {
  if (!value || typeof value !== "object" || Array.isArray(value)) return false;
  const kind = (value as Record<string, unknown>).kind;
  if (kind === "changes") return !("id" in value);
  return kind === "chat";
}

/** Narrow the generated JSON scalar to the server's validated identity list. */
export function workspaceTabOrderFromJson(value: unknown): WorkspaceTabOrder {
  if (!Array.isArray(value)) return { order: [] };
  const order: WorkspaceTabIdentity[] = [];
  const keys = new Set<string>();
  for (const valueIdentity of value) {
    if (isPresentationOnlyIdentity(valueIdentity)) continue;
    const identity = parseIdentity(valueIdentity);
    if (!identity) return { order: [] };
    const key = identity.kind === "details" || identity.kind === "changes"
      ? identity.kind
      : `${identity.kind}:${identity.id}`;
    if (keys.has(key)) return { order: [] };
    keys.add(key);
    order.push(identity);
  }
  return { order };
}

/** Strip identities retired from the durable workspace-tab contract. */
export function workspaceTabOrderForPersistence(
  order: readonly WorkspaceTabIdentity[],
): WorkspaceTabIdentity[] {
  return order.filter(
    (identity) => identity.kind !== "changes" && identity.kind !== "chat",
  );
}
