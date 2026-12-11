import { createRoot } from "react-dom/client";
import { ModalHost } from "../app/modal/ModalHost";
import { DialogHost } from "../app/shell/DialogHost";
import { WorktreeBlock } from "../features/agents/worktrees";
import { installT3WorktreeFixture, taskId, type FixtureStatus } from "./t3WorktreeAdoptionFixture";

declare global {
  interface Window {
    invokeWorktreeFixture: (command: string, args?: Record<string, unknown>) => Promise<unknown>;
    readWorktreeFixture: () => Promise<FixtureStatus>;
  }
}

void installT3WorktreeFixture({
  invoke: window.invokeWorktreeFixture,
  status: window.readWorktreeFixture,
}).then(() => {
  createRoot(document.getElementById("root")!).render(
    <><WorktreeBlock taskId={taskId} moduleId="module" /><ModalHost /><DialogHost /></>,
  );
});
