// Versioned key (client-localstorage-schema): bump the suffix on shape
// changes and migrate in readStudioWorkspacesValue.
const STUDIO_WORKSPACES_KEY = "studio.activeWorkspaceByBucket:v1";
const LEGACY_STUDIO_WORKSPACES_KEYS = [
  "studio.studio.activeWorkspaceByBucket",
  "studio.coding.activeWorkspaceByBucket",
];

// One entry per work-item bucket ever opened would grow forever; keep the
// most recently touched entries only.
const MAX_WORKSPACE_ENTRIES = 100;

export type StudioWorkspaceTarget =
  | { kind: "details" }
  | { kind: "changes" }
  | { kind: "doc"; relPath: string }
  | { kind: "terminal"; agentRunId: string }
  /** Presentation-only: stored as the run's terminal, never as chat. */
  | { kind: "chat"; agentRunId: string };

type DurableStudioWorkspaceTarget = Exclude<
  StudioWorkspaceTarget,
  { kind: "changes" } | { kind: "chat" }
>;

/**
 * The one mapping from a selected surface to what is saved: Changes restores
 * as Details and a chat tab restores as its run's terminal, so a reload lands
 * on the terminal tab.
 */
export function durableWorkspaceTarget(
  target: StudioWorkspaceTarget,
): DurableStudioWorkspaceTarget {
  if (target.kind === "changes") return { kind: "details" };
  if (target.kind === "chat") {
    return { kind: "terminal", agentRunId: target.agentRunId };
  }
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
    // A chat entry can only come from an older or foreign writer; it still
    // restores as the run's terminal.
    return { kind: "terminal", agentRunId: target.agentRunId };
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
  } catch {}
}
