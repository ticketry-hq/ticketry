/**
 * Studio chords pressed inside a run's chat view. The chat page holds the
 * keyboard, so the desktop host reports Studio's chords on the shared
 * `native-terminal-chord` event with the chat view's label (prefix
 * `agent-chat-`) as the handle. Each chord reaches the action its page
 * binding owns; tab, close and zoom chords act only on the chat that is
 * selected. Zoom keeps the keyboard in the chat: Studio's page zooms and the
 * chat page follows it, as T3 Code's own Command-plus does.
 */
import { useModalStore } from "../modal/modalStore";
import { toggleTerminalPanel } from "../../features/terminal-panel";
import { openModuleManager, useModuleManagerStore } from "../../features/module-manager/state";
import { routeTaskWorkspaceTabChord } from "../shell/ticket-workspace/selected-ticket/appNavigation";
import { activeWorkspaceChat, closeActiveWorkspaceChat } from "./chatNavigation";
import {
  isModulePosition,
  modulePositionActionId,
  routeModulePositionNavigation,
} from "./sharedNavigation";
import { disengageEditViewBody } from "./three-zone/threeZoneNavigation";
import { isAppZoomChord, runAppZoomChord } from "./appZoomChord";

export const AGENT_CHAT_HANDLE_PREFIX = "agent-chat-";

export function isAgentChatHandle(handle: string | undefined): boolean {
  return handle?.startsWith(AGENT_CHAT_HANDLE_PREFIX) ?? false;
}

function ownsKeyboard(runId: string | undefined): boolean {
  return Boolean(runId) &&
    useModalStore.getState().modalStack.length === 0 &&
    activeWorkspaceChat()?.runId === runId;
}

export function runChatChord(payload: { runId?: string; chord?: string } | undefined): void {
  if (useModuleManagerStore.getState().active) return;
  const chord = payload?.chord;
  const runId = payload?.runId;
  if (isAppZoomChord(chord)) {
    if (ownsKeyboard(runId)) runAppZoomChord(chord);
    return;
  }
  switch (chord) {
    case "close-tab":
      if (ownsKeyboard(runId)) closeActiveWorkspaceChat(runId);
      return;
    case "workspace-tab-next":
    case "workspace-tab-previous":
      if (ownsKeyboard(runId)) routeTaskWorkspaceTabChord(chord);
      return;
    case "body-disengage":
      if (ownsKeyboard(runId)) disengageEditViewBody();
      return;
    case "module-manager":
      if (ownsKeyboard(runId)) openModuleManager();
      return;
    case "panel-toggle":
      toggleTerminalPanel();
      return;
    case "settings":
      useModalStore.getState().openSettings();
      return;
  }
  const position = Number(chord?.match(/^module-position-(10|[1-9])$/)?.[1]);
  if (isModulePosition(position)) {
    routeModulePositionNavigation(null, modulePositionActionId(position));
  }
  // Any other chord (a newer host's) has no chat action in this build.
}
