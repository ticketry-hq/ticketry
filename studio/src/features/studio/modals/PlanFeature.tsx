// PlanFeature is a small state-machine helper, not a literal modal. The `n`
// keymap handler uses `startPlanFlow` to compose ModuleFolder → PromptInput →
// AgentPicker.
import {
  beginTerminalCreate,
  hasInitialPrompt,
} from "../../agents/terminal/create/launchTerminalCreate";
import type {
  TerminalCreateFlow,
  TerminalCreateRequest,
} from "../../agents/terminal/create/types";
import { useModalStore } from "../../../app/modal/modalStore";
import { getModuleFolder } from "../../module-links";
import { TEMP_TASK_ID } from "../../agents/types";
import {
  launchFailureMessage,
  launchInstantConversation,
  resolveRunHost,
  type RunHost,
  type TerminalProvider,
} from "../../agents/terminal";
import { chatAvailable, readChatOffered } from "../../agent-chat";
import { chatMayHaveStartedMessage } from "../../conversations/composer/composerLaunchNotices";
import { openConversationComposer } from "../../conversations/composer/conversationComposerStore";
import { readDefaultHost } from "../../settings";
import { useStudioStore } from "../../projects";
import { useClientStore } from "../../../state/clientStore";
import { openTerminalPanel } from "../../terminal-panel";
import { beginTaskLaunch } from "../../workspace-state/taskLaunchIntent";
import { getWorkItemSnapshot } from "../../work-items";

function selectScratchWorkspace(): void {
  useClientStore.getState().selectTask(TEMP_TASK_ID);
}

// The Studio adapter for the shared terminal-create launcher (CODIN-839): it
// wires the launcher's abstract steps onto Studio's existing modal chain. The
// launcher owns the sequencing; this only says how each step is presented.
function studioPlanFlow(): TerminalCreateFlow {
  const modal = useModalStore.getState();
  // The agent-picker payload merges any supplied prompt (empty in Studio's `n`
  // path, where PromptInput collects it before this step is reached).
  const agentPayload = (req: TerminalCreateRequest) => ({
    mode: "plan",
    projectId: req.projectId,
    moduleId: req.moduleId,
    onLaunched: selectScratchWorkspace,
    ...(hasInitialPrompt(req) ? { initialPrompt: req.initialPrompt } : {}),
  });
  return {
    hasModuleFolder(moduleId) {
      return Boolean(getModuleFolder(moduleId));
    },
    openFolderGate(req) {
      // Resume the same launch after the folder saves: chain through the prompt
      // step unless a prompt was already supplied, then agent choice.
      const nextPayload = hasInitialPrompt(req)
        ? { next: "agent-picker", nextPayload: agentPayload(req) }
        : {
            next: "prompt-input",
            nextPayload: {
              next: "agent-picker",
              nextPayload: agentPayload(req),
            },
          };
      modal.pushModal({
        type: "module-folder",
        payload: { moduleId: req.moduleId, ...nextPayload },
      });
    },
    openPromptInput(req) {
      modal.pushModal({
        type: "prompt-input",
        payload: { next: "agent-picker", nextPayload: agentPayload(req) },
      });
    },
    openAgentPicker(req) {
      modal.pushModal({ type: "agent-picker", payload: agentPayload(req) });
    },
  };
}

/**
 * Kick off the planning flow through the shared terminal-create launcher
 * (CODIN-839). The launcher decides the folder gate → optional prompt →
 * required agent sequence; `studioPlanFlow` presents each step via Studio's
 * modal chain. Behaviour is unchanged from the user's point of view.
 */
export function startPlanFlow(): void {
  const { selectedProjectId } = useStudioStore.getState();
  const { selectedModuleId } = useClientStore.getState();
  if (!selectedProjectId || !selectedModuleId) return;
  const req: TerminalCreateRequest = {
    projectId: selectedProjectId,
    moduleId: selectedModuleId,
  };
  beginTerminalCreate(req, studioPlanFlow());
}

/** Tells the person a Conversation did not start, with the reason. */
export function notifyConversationLaunchFailure(message: string): void {
  useModalStore.getState().notifyUser({
    id: `conversation-launch:${crypto.randomUUID()}`,
    severity: "error",
    title: "Conversation did not start",
    message,
    acknowledgementLabel: "Close",
  });
}

/**
 * A chat start that failed where the chat may already exist, after the
 * composer closed. It must not say "did not start": it may have.
 */
export function notifyConversationLaunchUnconfirmed(reason: string): void {
  useModalStore.getState().notifyUser({
    id: `conversation-launch-unconfirmed:${crypto.randomUUID()}`,
    severity: "warning",
    title: "Conversation may have started",
    message: chatMayHaveStartedMessage(reason),
    acknowledgementLabel: "Close",
  });
}

function launchSelectedConversation(
  projectId: string,
  moduleId: string,
  options: InstantConversationOptions,
): void {
  void launchInstantConversation({
    projectId,
    moduleId,
    provider: options.provider,
    prompt: options.prompt,
  }).catch((error) => {
    notifyConversationLaunchFailure(launchFailureMessage(error));
  });
}

export interface InstantConversationOptions {
  provider?: TerminalProvider;
  prompt?: string;
  /** The host already resolved by the caller; omitted, the saved default decides. */
  host?: RunHost;
}

/**
 * Runs `launch` for the selected module once it has a folder: at once, or
 * after the module-folder gate saves one. Returns false when no project or
 * module is selected, so nothing can launch.
 */
export function withSelectedModuleFolder(
  launch: (projectId: string, moduleId: string) => void,
): boolean {
  const tasks = {
    ...useStudioStore.getState(),
    ...useClientStore.getState(),
  };
  const { selectedProjectId, selectedModuleId } = tasks;
  if (!selectedProjectId || !selectedModuleId) return false;
  if (!getModuleFolder(selectedModuleId)) {
    useModalStore.getState().pushModal({
      type: "module-folder",
      payload: {
        moduleId: selectedModuleId,
        onSaved: () => launch(selectedProjectId, selectedModuleId),
      },
    });
    return true;
  }
  launch(selectedProjectId, selectedModuleId);
  return true;
}

function startTerminalConversation(options: InstantConversationOptions): void {
  withSelectedModuleFolder((projectId, moduleId) =>
    launchSelectedConversation(projectId, moduleId, options)
  );
}

/**
 * Launch an Instant conversation. With no options it uses the configured
 * global default and the user types in its terminal; the inline composer
 * passes its chosen provider and first message. A chat needs a first message,
 * so an entry with no prompt whose saved default host is Chat opens the
 * composer preset to Chat instead of launching. Where Chat is not offered
 * (macOS before 14, D-46) a saved Chat default starts a terminal.
 */
export function startInstantChangeFlow(
  options: InstantConversationOptions = {},
): void {
  if (!options.prompt && !options.host && chatAvailable()) {
    void Promise.all([readDefaultHost(), readChatOffered()]).then(([defaultHost, offered]) => {
      if (resolveRunHost(null, defaultHost, offered) === "t3_thread") {
        openConversationComposer({ host: "t3_thread" });
        return;
      }
      startTerminalConversation(options);
    });
    return;
  }
  startTerminalConversation(options);
}

function selectedTaskLaunchContext(): {
  projectId: string;
  moduleId: string;
  taskId: string;
} | null {
  const tasks = {
    ...useStudioStore.getState(),
    ...useClientStore.getState(),
  };
  const { selectedProjectId, selectedModuleId, selectedTaskId } = tasks;
  if (
    !selectedProjectId ||
    !selectedModuleId ||
    !selectedTaskId ||
    selectedTaskId === TEMP_TASK_ID
  ) return null;
  const selected = getWorkItemSnapshot(selectedTaskId);
  if (!selected) return null;
  return {
    projectId: selectedProjectId,
    moduleId: selectedModuleId,
    taskId: selectedTaskId,
  };
}

/** The agent picker for one ticket; the workspace showing it records the launch. */
export function ticketAgentPicker(context: { projectId: string; moduleId: string; taskId: string }) {
  return {
    mode: "open" as const,
    ...context,
    onTerminal: openTerminalPanel,
    onLaunching: () => beginTaskLaunch(context.taskId),
  };
}

/** Equivalent entry for `o` (open agent on selected task). */
export function startOpenFlow(): void {
  const modal = useModalStore.getState();
  const context = selectedTaskLaunchContext();
  if (!context) return;
  const folder = getModuleFolder(context.moduleId);
  if (!folder) {
    modal.pushModal({
      type: "module-folder",
      payload: {
        moduleId: context.moduleId,
        next: "agent-picker",
        nextPayload: ticketAgentPicker(context),
      },
    });
    return;
  }
  modal.pushModal({
    type: "agent-picker",
    payload: ticketAgentPicker(context),
  });
}

/** Entry for shift+enter (open with prompt). */
export function startOpenWithPromptFlow(): void {
  const modal = useModalStore.getState();
  const context = selectedTaskLaunchContext();
  if (!context) return;
  const folder = getModuleFolder(context.moduleId);
  if (!folder) {
    modal.pushModal({
      type: "module-folder",
      payload: {
        moduleId: context.moduleId,
        next: "prompt-input",
        nextPayload: {
          next: "agent-picker",
          nextPayload: { mode: "open-with-prompt", ...context },
        },
      },
    });
    return;
  }
  modal.pushModal({
    type: "prompt-input",
    payload: {
      next: "agent-picker",
      nextPayload: { mode: "open-with-prompt", ...context },
    },
  });
}
