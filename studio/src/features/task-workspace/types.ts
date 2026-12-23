import type { ReactNode } from "react";
import type { ForegroundOwner } from "../agents/terminal";

/** Taskless scratch run intents offered by the scratch launcher menu. */
export type ScratchLaunchMode = "plan" | "instant";

export interface TicketLaunchContext {
  projectId: string;
  moduleId: string | null;
  taskId: string;
}

export interface ScratchLaunchContext {
  kind: "scratch";
  onChooseMode: (mode: ScratchLaunchMode) => void;
}

/**
 * How a workspace starts an agent, by kind (CODIN-1020). A task workspace has
 * its host's start box. A scratch workspace gets the tab strip's `＋ Agent`,
 * which asks for the run mode in an inline menu and hands it back to its
 * host, which owns module choice and the shared folder → prompt → provider
 * create flow.
 */
export type WorkspaceLauncherContext =
  | ({ kind: "task" } & TicketLaunchContext)
  | ScratchLaunchContext;

/** Host identity, presentation authority, and entry intent for a retained workspace. */
export interface TaskWorkspaceProps {
  bucket: string | null;
  projectId: string | null;
  moduleId: string | null;
  owner: ForegroundOwner;
  /** Whether this host may present and focus its retained workspace. Defaults to true. */
  workspaceActive?: boolean;
  details: ReactNode;
  /** Starts an agent on the ticket; pinned over an open document. */
  startBox?: ReactNode;
  launchContext?: WorkspaceLauncherContext | null;
  /** A nonzero Details-entry signal, preserving the existing host entry behavior. */
  entrySignal?: number;
  onBeforeFirstTab?: () => void;
  /** True only for an issue-drawer workspace. Defaults to false. */
  modal?: boolean;
  /** Enters the existing conversation and selects its session when projected. */
  conversationRunId?: string | null;
  conversationTitle?: string | null;
}
