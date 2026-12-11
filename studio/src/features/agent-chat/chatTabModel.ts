import type { BoardRunLocation } from "../agents/status";
import type { SessionTab } from "../agents/terminal";
import type { InstantRunTicket } from "../agents/terminal";
import { taskChatName, type TaskChatRun } from "./taskChatRuns";

/** What one chat tab presents. */
export interface ChatTab {
  readonly runId: string;
  /** A run on the chat host (its own Conversation), not a terminal run's development thread. */
  readonly hosted: boolean;
  /** The terminal tab the chat sits beside; null for a hosted chat, which has none. */
  readonly terminalSessionId: string | null;
  readonly label: string;
  /** Name within a ticket; conversation and development tabs use Chat. */
  readonly ticketChatName?: string;
  readonly ended: boolean;
  /** How an ended chat run ended: exited, lost, terminated or failed. */
  readonly endKind: string | null;
  /** A turn started on the chat host after the run ended. */
  readonly outsideActivityAt: string | null;
  readonly location?: BoardRunLocation | null;
}

export type ChatTabs = ReadonlyMap<string, ChatTab>;

export const NO_CHAT_TABS: ChatTabs = new Map();

export interface ChatTabSources {
  /** Whether this build offers chat at all. */
  readonly available: boolean;
  /** The workspace's terminal tabs. */
  readonly terminalTabs: readonly SessionTab[];
  /** Development thread map: whether a terminal run has a thread. */
  readonly hasDevThread: (runId: string) => boolean;
  /** Development chat tabs the user closed in this page. */
  readonly dismissed: ReadonlySet<string>;
  /** The Conversations row this workspace presents, if any. */
  readonly conversationRunId: string | null;
  /** That module's ticket rows. */
  readonly tickets: readonly InstantRunTicket[];
  /** The ticket's own chat-hosted runs (a ticket workspace), from `selectTaskChatRuns`. */
  readonly taskChatRuns?: readonly TaskChatRun[];
  /** That ticket's title: a ticket Chat tab is named "Chat for <ticket title>". */
  readonly ticketTitle?: string | null;
}

/**
 * The workspace's chat tabs, keyed by run.
 *
 * A hosted chat (a ticket row on the chat host, live or ended) is its own
 * Conversation: its tab is shown when the workspace presents that row. A
 * ticket's chat-hosted runs each get a Chat tab with no terminal tab. The
 * development thread map adds a chat tab beside a terminal run's tab, unless
 * the user closed it in this page.
 */
export function chatTabsFor(sources: ChatTabSources): ChatTabs {
  if (!sources.available) return NO_CHAT_TABS;
  const tabs = new Map<string, ChatTab>();
  const hosted = sources.conversationRunId
    ? sources.tickets.find(
      (ticket) => ticket.agentRunId === sources.conversationRunId && ticket.host === "t3_thread",
    )
    : undefined;
  if (hosted) {
    tabs.set(hosted.agentRunId, {
      runId: hosted.agentRunId,
      hosted: true,
      terminalSessionId: null,
      label: hosted.title,
      ended: hosted.endedAt !== null,
      endKind: hosted.endKind,
      outsideActivityAt: hosted.outsideActivityAt,
    });
  }
  for (const run of sources.taskChatRuns ?? []) {
    if (tabs.has(run.runId)) continue;
    tabs.set(run.runId, {
      runId: run.runId,
      hosted: true,
      terminalSessionId: null,
      label: sources.ticketTitle || "Chat",
      ticketChatName: taskChatName(run),
      ended: run.ended,
      endKind: run.endKind,
      outsideActivityAt: run.outsideActivityAt,
      ...(run.location ? { location: run.location } : {}),
    });
  }
  for (const terminal of sources.terminalTabs) {
    const runId = terminal.meta.agentRunId;
    if (!runId || tabs.has(runId) || sources.dismissed.has(runId)) continue;
    if (!sources.hasDevThread(runId)) continue;
    tabs.set(runId, {
      runId,
      hosted: false,
      terminalSessionId: terminal.id,
      label: "Chat",
      ended: false,
      endKind: null,
      outsideActivityAt: null,
    });
  }
  return tabs;
}
