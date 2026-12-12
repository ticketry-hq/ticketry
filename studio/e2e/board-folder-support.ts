import type { Page } from "@playwright/test";
import type { ChatMoveRequest } from "../src/runtime/moveChat";
import type { PrepareBoardModuleFolder } from "../src/runtime/moduleRepository";
import { wrapBrowserRuntime } from "./browser-runtime-support";

export const sourceRepository = {
  sourceMacId: "mini",
  repositoryAddress: "https://git.example.test/team/repo.git",
};

/** The board roster name of the Mac that recorded `sourceRepository`. */
export const sourceMacName = "Mini";

export const movedWorkflowRun = "20000000000040008000000000000003";

/** The refusal native folder setup returns when `git clone` fails (module_folder.rs). */
export const cloneFailed = "Clone failed. Check that Git on this Mac can access the repository, then retry.";

export const checkoutBlocked = "Git would overwrite untracked files in the destination worktree. Move those files to a safe location on the destination Mac and retry Move.";

export const pushFailed = "Git could not push the ticket branch. Resolve the push issue on the source Mac and retry Move.";

export async function mockBoardFolderRuntime(page: Page, {
  loseMoveReply = false,
  failFirstClone = false,
  sendRefusals = [],
}: {
  loseMoveReply?: boolean;
  failFirstClone?: boolean;
  sendRefusals?: readonly ("consent" | "push" | "checkout")[];
} = {}) {
  const preparations: PrepareBoardModuleFolder[] = [];
  const moves: ChatMoveRequest[] = [];
  const prompts: string[] = [];
  // Kept here, not in the page, so a reload does not fail the clone again.
  let cloneFailures = failFirstClone ? 1 : 0;
  const pendingSendRefusals = [...sendRefusals];
  await page.exposeFunction("recordBoardFolderPreparation", (request: PrepareBoardModuleFolder) => {
    preparations.push(request);
    if (request.mode !== "clone" || cloneFailures === 0) return false;
    cloneFailures -= 1;
    return true;
  });
  await page.exposeFunction("recordBoardChatMove", (request: ChatMoveRequest) => {
    moves.push(request);
    if (loseMoveReply && request.destinationMacId === "laptop" && moves.length === 1) return "lost";
    if (request.destinationMacId === sourceRepository.sourceMacId) return pendingSendRefusals.shift() ?? null;
    return null;
  });
  await page.exposeFunction("recordBoardChatResolution", (prompt: string) => prompts.push(prompt));
  await wrapBrowserRuntime(page, `
const sourceRepository = ${JSON.stringify(sourceRepository)};
export function createBrowserRuntime(options) {
  return {
    ...originalBrowserRuntime(options),
    prepareBoardModuleFolder: async (request) => {
      const cloneFails = await window.recordBoardFolderPreparation(request);
      if (request.mode === "existing") throw "This folder is not a checkout of the board repository.";
      // Tauri rejects with the native refusal string itself.
      if (cloneFails) throw ${JSON.stringify(cloneFailed)};
    },
    chatMove: {
      subscribe(runId, listener) {
        const target = runId.startsWith("board:")
          ? { macId: "laptop", here: true, name: "Laptop", availability: { kind: "needs-folder", repository: sourceRepository } }
          : { macId: "mini", here: false, name: "Mini", availability: { kind: "ready" } };
        listener([target]);
        return () => {};
      },
      async move(request) {
        const outcome = await window.recordBoardChatMove(request);
        if (outcome === "lost") throw new Error("Move reply lost");
        if (outcome === "consent") {
          return { kind: "refused", reason: "Mini no longer accepts launches from other Macs.", codeCopied: false, retrySameOperation: true };
        }
        if (outcome === "checkout") {
          return { kind: "checkout_blocked", reason: ${JSON.stringify(checkoutBlocked)} };
        }
        if (outcome === "push") {
          return { kind: "refused", reason: ${JSON.stringify(pushFailed)}, codeCopied: false, retrySameOperation: true };
        }
        return request.destinationMacId === "laptop" ? { kind: "moved", destinationRunId: "${movedWorkflowRun}", destinationMacId: "laptop" } : {
          kind: "conflict", sourceMacName: "Laptop", destinationMacName: "Mini",
        };
      },
      startConflictResolution: async (runId, prompt) => { await window.recordBoardChatResolution(prompt); },
    },
  };
}
`);
  await page.route("**/graphql", async (route) => {
    const operation = route.request().postDataJSON()?.operationName;
    if (operation === "LoadBoardSharingMacs") {
      return route.fulfill({ json: { data: { boardMacs: {
        __typename: "BoardMacsConnection",
        nodes: [{ __typename: "BoardMacs", id: sourceRepository.sourceMacId, name: sourceMacName, person: null }],
      } } } });
    }
    if (operation !== "LoadBoardModuleRepositories") return route.fallback();
    return route.fulfill({ json: { data: { boardModuleFolderPresence: {
      __typename: "BoardModuleFolderPresenceConnection",
      nodes: [{
        __typename: "BoardModuleFolderPresence",
        boardMacId: sourceRepository.sourceMacId,
        repositoryAddress: sourceRepository.repositoryAddress,
      }],
    } } } });
  });
  return { preparations, moves, prompts };
}
