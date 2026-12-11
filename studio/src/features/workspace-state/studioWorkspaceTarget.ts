// Versioned key (client-localstorage-schema): bump the suffix on shape
// changes and migrate in readStudioWorkspacesValue. v2 stores a chat tab as
// itself; every v1 entry is a valid v2 entry, so v1 is read as it is.
const STUDIO_WORKSPACES_KEY = "studio.activeWorkspaceByBucket:v2";
const LEGACY_STUDIO_WORKSPACES_KEYS = [
  "studio.activeWorkspaceByBucket:v1",
  "studio.studio.activeWorkspaceByBucket",
  "studio.coding.activeWorkspaceByBucket",
];

// One entry per work-item bucket ever opened would grow forever; keep the
// most recently touched entries only.
const MAX_WORKSPACE_ENTRIES = 100;
const targetListeners = new Set<() => void>();

/** Observe remembered tab choices after their durable identities have been written. */
export function subscribeStudioWorkspaceTargets(listener: () => void): () => void {
  targetListeners.add(listener);
  return () => { targetListeners.delete(listener); };
}

export type StudioWorkspaceTarget =
  | { kind: "details" }
  | { kind: "changes" }
  | { kind: "doc"; relPath: string }
  | { kind: "terminal"; agentRunId: string }
  /** A run's chat tab, restored as itself. */
  | { kind: "chat"; agentRunId: string };

type DurableStudioWorkspaceTarget = Exclude<
  StudioWorkspaceTarget,
  { kind: "changes" }
>;

/**
 * The one mapping from a selected surface to what is saved: Changes restores
 * as Details; everything else, a chat tab included, restores as itself.
 */
export function durableWorkspaceTarget(
  target: StudioWorkspaceTarget,
): DurableStudioWorkspaceTarget {
  if (target.kind === "changes") return { kind: "details" };
  return target;
}

function parseStudioWorkspaceTarget(
  value: unknown,
): StudioWorkspaceTarget | null {
  if (!value || typeof value !== "object") return null;
  const target = value as Record<string, unknown>;
  if (target.kind === "details") return { kind: "details" };
  // Changes used to be a task-local tab. Its saved target has no origin
  // snapshot, so it cannot safely restore the independent review workspace.
  if (target.kind === "changes") return { kind: "details" };
  if (target.kind === "doc" && typeof target.relPath === "string") {
    return { kind: "doc", relPath: target.relPath };
  }
  if (
    (target.kind === "terminal" || target.kind === "chat") &&
    typeof target.agentRunId === "string"
  ) {
    return { kind: target.kind, agentRunId: target.agentRunId };
  }
  return null;
}

function readStudioWorkspacesValue(): string {
  const current = localStorage.getItem(STUDIO_WORKSPACES_KEY);
  if (current !== null) return current;
  for (const legacyKey of LEGACY_STUDIO_WORKSPACES_KEYS) {
    const legacy = localStorage.getItem(legacyKey);
    if (legacy !== null) {
      localStorage.setItem(STUDIO_WORKSPACES_KEY, legacy);
      localStorage.removeItem(legacyKey);
      return legacy;
    }
  }
  return "{}";
}

export function readStudioWorkspaceTarget(
  bucket: string,
): StudioWorkspaceTarget | null {
  try {
    const parsed = JSON.parse(readStudioWorkspacesValue());
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
      return null;
    }
    const targets = parsed as Record<string, unknown>;
    const saved = targets[bucket];
    const target = parseStudioWorkspaceTarget(saved);
    if (
      saved &&
      typeof saved === "object" &&
      !Array.isArray(saved) &&
      (saved as Record<string, unknown>).kind === "changes"
    ) {
      targets[bucket] = { kind: "details" };
      localStorage.setItem(STUDIO_WORKSPACES_KEY, JSON.stringify(targets));
    }
    return target;
  } catch {
    return null;
  }
}

export function rememberStudioWorkspaceTarget(
  bucket: string,
  target: StudioWorkspaceTarget,
): void {
  try {
    const parsed = JSON.parse(readStudioWorkspacesValue());
    const current =
      parsed && typeof parsed === "object" && !Array.isArray(parsed)
        ? (parsed as Record<string, unknown>)
        : {};
    // Re-insert the touched bucket last (insertion order = recency), then
    // drop the oldest entries beyond the cap.
    delete current[bucket];
    const durableTarget = durableWorkspaceTarget(target);
    const entries = [
      ...Object.entries(current),
      [bucket, durableTarget] as const,
    ];
    localStorage.setItem(
      STUDIO_WORKSPACES_KEY,
      JSON.stringify(
        Object.fromEntries(entries.slice(-MAX_WORKSPACE_ENTRIES)),
      ),
    );
  } catch {
    return;
  }
  for (const listener of targetListeners) listener();
}

export function readStudioWorkspaceTargets(): Record<string, StudioWorkspaceTarget> {
  try {
    const parsed: unknown = JSON.parse(readStudioWorkspacesValue());
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return {};
    return Object.fromEntries(Object.entries(parsed).flatMap(([bucket, value]) => {
      const target = parseStudioWorkspaceTarget(value);
      return target ? [[bucket, target]] : [];
    }));
  } catch {
    return {};
  }
}

export function replaceStudioWorkspaceTargets(targets: Record<string, StudioWorkspaceTarget>): void {
  try {
    const entries = Object.entries(targets).slice(-MAX_WORKSPACE_ENTRIES);
    localStorage.setItem(STUDIO_WORKSPACES_KEY, JSON.stringify(
      Object.fromEntries(entries.map(([bucket, target]) => [bucket, durableWorkspaceTarget(target)])),
    ));
  } catch {}
}
