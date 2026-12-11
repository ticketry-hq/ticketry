import type { DesktopInvoke } from "./desktopRuntime";
import type { T3WorktreeAdoptionRuntime, T3WorktreePreview } from "./t3WorktreeAdoption";
import type { WorktreeStatus } from "../features/agents/worktrees";

function readStatus(status: WorktreeStatus): WorktreeStatus {
  if (!status || !["none", "no_repo", "worktree"].includes(status.kind) ||
      typeof status.adopted_from_t3 !== "boolean" || typeof status.is_shared !== "boolean") {
    throw new Error("Ticketry could not read the updated worktree status.");
  }
  return status;
}

export function desktopT3WorktreeAdoption(invoke: DesktopInvoke): T3WorktreeAdoptionRuntime {
  return {
    async preview(request) {
      const preview = await invoke<T3WorktreePreview>("desktop_preview_t3_worktree_adoption", { ...request });
      if (!preview || ![preview.chatTitle, preview.checkoutPath, preview.branch, preview.head]
        .every((field) => typeof field === "string" && field.trim())) {
        throw new Error("Ticketry could not read the checked T3 Code chat and checkout.");
      }
      return preview;
    },
    adopt: async (request) => readStatus(await invoke("desktop_adopt_t3_worktree", { ...request })),
    unlink: async (request) => readStatus(await invoke("desktop_unlink_t3_worktree", { ...request })),
  };
}
