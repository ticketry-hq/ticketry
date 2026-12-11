import type { DirectoryTrustResult } from "../runtime";
import type { DesktopInvoke } from "../runtime/desktopRuntime";

export const taskId = "adoption-ticket";
export const t3Preview = {
  chatTitle: "Implement checkout review",
  checkoutPath: "/private/tmp/t3/review",
  branch: "t3/review",
  head: "0123456789abcdef0123456789abcdef01234567",
};

export const availableWorktree = {
  __typename: "WorktreeStatusView",
  kind: "none",
  task_id: taskId,
  top_level_task_id: taskId,
  is_shared: false,
  adopted_from_t3: false,
  branch: null,
  base_branch: null,
  base_commit: null,
  path: null,
  state: null,
  clean: null,
  dirty: null,
  ahead: null,
  behind: null,
  conflict: null,
  checkout_present: null,
  ephemeral: false,
  reason: null,
};

export const linkedWorktree = {
  ...availableWorktree,
  kind: "worktree",
  adopted_from_t3: true,
  branch: t3Preview.branch,
  base_branch: "main",
  base_commit: t3Preview.head,
  path: t3Preview.checkoutPath,
  state: "active",
  clean: false,
  dirty: true,
  ahead: 1,
  behind: 0,
  conflict: false,
  checkout_present: true,
};

export type FixtureStatus = typeof availableWorktree | typeof linkedWorktree;

export async function installT3WorktreeFixture({
  invoke, status, platform = "desktop", trust,
}: {
  invoke: (command: string, args?: Record<string, unknown>) => Promise<unknown>;
  status: () => FixtureStatus | Promise<FixtureStatus>;
  platform?: "desktop" | "browser";
  trust?: (provider: string, directory: string, approval: string | null) => Promise<DirectoryTrustResult>;
}) {
  const { initializeStudioRuntime } = await import("../runtime");
  const { createDesktopRuntime } = await import("../runtime/desktopRuntime");
  const runtime = await createDesktopRuntime({
    invoke: (async (command, args) => {
      if (command === "desktop_runtime_configuration") {
        return {
          serviceHealth: { state: "ready", service: null, message: null, logPointer: null },
          initialNotices: [],
        };
      }
      if (command === "desktop_prepare_directory_trust") {
        const directory = args?.directory as string;
        return trust
          ? trust(args?.provider as string, directory, args?.approval as string | null)
          : { status: "already_trusted", approval: null, directory };
      }
      return invoke(command, args);
    }) as DesktopInvoke,
    createGraphQlProxy: () => ({
      graphql_execute: async (json) => {
        const { operationName } = JSON.parse(json);
        if (operationName !== "WorktreeStatus") throw new Error(`Unexpected request ${operationName}`);
        return JSON.stringify({ data: { worktree_status: await status() } });
      },
      graphql_subscribe: async () => "",
      graphql_unsubscribe: async () => true,
    }),
  });
  initializeStudioRuntime({ ...runtime, platform });
}
