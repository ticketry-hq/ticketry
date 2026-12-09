import { useEffect } from "react";

import type { WorkspaceTabIdentity } from "./types";

type RequestSurfaceFocus = (tab: WorkspaceTabIdentity) => void;

/**
 * Focus hand-off to a mounted workspace from an action outside it. Closing a
 * chat moves the selection in `closeChat`, not in the workspace hook; the
 * workspace showing a bucket registers its surface-focus request here so the
 * action can ask it to focus the tab that took over, under the workspace's
 * own focus authority. Runtime callbacks, not application state, as in the
 * terminal focus registry.
 */
const requests = new Map<string, RequestSurfaceFocus>();

export function useSurfaceFocusHandoff(
  bucket: string | null,
  request: RequestSurfaceFocus,
): void {
  useEffect(() => {
    if (!bucket) return undefined;
    requests.set(bucket, request);
    return () => {
      if (requests.get(bucket) === request) requests.delete(bucket);
    };
  }, [bucket, request]);
}

/** Asks the workspace showing `bucket` to focus `tab`; nothing when none is mounted. */
export function requestWorkspaceSurfaceFocus(bucket: string, tab: WorkspaceTabIdentity): void {
  requests.get(bucket)?.(tab);
}
