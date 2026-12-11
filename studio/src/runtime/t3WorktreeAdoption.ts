import type { WorktreeStatus } from "../features/agents/worktrees";

export interface T3WorktreePreview {
  chatTitle: string;
  checkoutPath: string;
  branch: string;
  head: string;
}

interface T3WorktreeChat {
  taskId: string;
  chat: string;
}

interface T3WorktreeOperation {
  taskId: string;
  operationId: string;
}

export interface T3WorktreeAdoptionRuntime {
  preview(request: T3WorktreeChat): Promise<T3WorktreePreview>;
  adopt(request: T3WorktreeChat & T3WorktreeOperation & {
    expectedCheckoutPath: string;
    expectedBranch: string;
    expectedHead: string;
  }): Promise<WorktreeStatus>;
  unlink(request: T3WorktreeOperation): Promise<WorktreeStatus>;
}
