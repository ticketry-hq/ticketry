// Terminal module — the one seam for presenting and launching agent terminal
// sessions (deep-component refactor; mirrors the backend's terminals Session
// module, CODIN-800).
//
// Import from this file, except for the deliberately narrow appNavigation and
// terminal-create entrypoints used by app coordinators. Everything under
// ./internal — the WS client, xterm/WS entry pool, session-store mutation
// internals, and foreground registry — remains implementation.
//
// The interface, by intent:
//   launchAgent                   creates a run (the spawn verb, separate from display)
//   useTaskSessions / useActiveSession
//                                  the tab-strip queries: a bucket's ordered
//                                  terminal tabs (with lifecycle) + focused tab
//   useTerminalStore               tab/launch mutations and workspace-store
//                                  reads (transitional width — prefer the hooks
//                                  above for queries; treat additions as
//                                  interface changes)

export { LifecycleBadge } from "./LifecycleBadge";
export { Terminal } from "./Terminal";
export { RetainedTerminalViewers } from "./RetainedTerminalViewers";
// The modal bodies (AgentPicker, ModuleFolder, PromptInput) are deliberately
// NOT value re-exported: ModalHost lazy-imports them from their own public
// leaf entrypoints, and a value re-export here would drag their whole UI
// graph into every hub consumer's dev module graph (bundle-barrel-imports).
// Their payload types are erased at compile time and stay for convenience.
export type { Agent, AgentPickerPayload } from "./AgentPicker";
export type { PromptInputPayload } from "./PromptInput";
export {
  highestAttentionState,
  presentLifecycle,
  reduceLifecycle,
} from "./lifecycle";
export type {
  LifecycleEvent,
  LifecycleEventKind,
  LifecycleEventSource,
  LifecyclePresentation,
  LifecycleState,
  TerminalPresentationState,
  LifecycleTone,
} from "./lifecycle";
export type { ModuleFolderPayload } from "./ModuleFolder";

export {
  useTaskSessions,
  useActiveSession,
  type SessionTab,
} from "./hooks";
// Terminal presentation rule (#694): the launch-state label, its duplicate
// ordinals, hover/accessible text, and the provider colour tokens. Active tabs
// and dormant history chips share it so their vocabularies cannot drift.
export { presentTerminalRuns } from "./presentation/terminalRunPresentation";
export type {
  TerminalRunFacts,
  TerminalRunPresentation,
} from "./presentation/terminalRunPresentation";
export {
  isTerminalProvider,
  providerToneClasses,
  providerTextClass,
  type TerminalProvider,
} from "./presentation/providerPresentation";
export { isLiveTerminalState } from "./presentation/terminalLiveness";
export {
  excludeResumableTerminalRuns,
  selectWorkspaceTerminalRuns,
} from "./runTabRestoration";
// Ended runs are no longer pushed by the status stream; a Story and a module
// scratch workspace each read their own through the generated WorkItem model.
export {
  useModuleScratchEndedRuns,
  useModuleScratchEndedRunRead,
  useStoryEndedRuns,
  useStoryEndedRunRead,
} from "./workItemRunRestoration";
export {
  presentDormantTerminalChips,
  type DormantTerminalChip,
} from "./presentation/dormantTerminalChips";
export {
  usePersistedTerminalSessions,
  useResumableTerminalSessions,
  useResumableTerminalSessionRead,
  useScratchTerminalSessions,
} from "./queries";

// The store hook plus the pure keys/types hosts need to address sessions.
// Deliberately named — the selector library and mutation internals stay in
// ./internal (module tests reach them white-box).
export {
  bucketFor,
  bucketOfMeta,
  isScratchBucket,
  scratchBucketId,
  useTerminalStore,
  type SessionMeta,
  type SessionStatus,
} from "./internal/sessionStore";
export { useClientStore as useWorkspaceTabsStore } from "../../../state/clientStore";
export {
  launchAgent,
  attachToRun,
  ackTerminal,
} from "./internal/actions";
export { launchInstantConversation } from "./instantConversationLaunch";
export {
  instantRunTicketFor,
  useInstantRunTickets,
  useInstantRunTicketsIncludingClosed,
  useInstantRunTicketsRead,
  type InstantRunTicket,
} from "./instantRunTickets";
export {
  launchChatConversation,
  resolveRunHost,
  type ChatLaunchRefusal,
  type ChatLaunchResult,
  type RunHost,
} from "./chatConversationLaunch";
export {
  acknowledgeChatOutsideActivity,
  closeChatConversation,
  endChatConversation,
  reopenChatConversation,
} from "./internal/chatConversationTransport";
export { useInstantRunTicketTitle } from "./instantRunTicketTitle";
export { UpdateInstantConversationTitleDocument } from "./generated/updateInstantConversationTitle.documents";

// Shared terminal-create launcher (CODIN-839): folder gate → optional prompt →
// required agent → scratch planning launch. Studio create surfaces consume the
// same seam.
export {
  beginTerminalCreate,
  launchScratchPlanning,
  hasInitialPrompt,
} from "./create/launchTerminalCreate";
export type {
  TerminalCreateRequest,
  TerminalCreateFlow,
  ScratchPlanningLaunch,
} from "./create/types";

// Foreground arbitration helpers. `<Terminal>` absorbs claim handling, so most
// callers never need these; exported for the shells that reason about
// ownership transfer explicitly (and their tests).
export {
  foregroundKey,
  isStudioEligible,
  resolveOwner,
  useTerminalForegroundStore,
  type ForegroundOwner,
} from "./internal/foregroundStore";
export { focusTerminal } from "./internal/terminalRegistry";
export {
  hasFocusedTerminalInput,
  isTerminalInputElement,
} from "./internal/terminalInputFocus";
export { launchFailureMessage } from "./internal/launchFailure";
export {
  launchDefaultAgent,
  type ChosenRunHost,
  type RunItemOutcome,
} from "./internal/launchDefaultAgent";
export { createWorkItemShell } from "./workItemShell";
export { refreshTerminalHoldings } from "./refresh";
export {
  CreateModuleShellDocument,
  ModuleShellSessionsDocument,
} from "./generated/terminalSessions.documents";
export { TEMP_TASK_ID } from "../types";
export { modalOcclusionActive, useModalOcclusionActive } from "./internal/modalOcclusion";
// Placement primitives shared with other native views over a tab body (the
// agent-chat feature's chat views).
export {
  clippedNativeTerminalFrame,
  type NativeTerminalFrame,
} from "./internal/nativeTerminalFrame";
export { WEBVIEW_OVERLAY_SELECTOR } from "./internal/useNativeWebViewSiblingInteraction";
