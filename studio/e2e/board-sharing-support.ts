import { expect, type Page } from "@playwright/test";
import { wrapBrowserRuntime } from "./browser-runtime-support";
import type { BoardPeerStatus, BoardSharingStatus, LaunchOnBoardMacAnswer, LaunchOnBoardMacRequest } from "../src/runtime/boardSharing";

const linked: BoardSharingStatus = {
  enabled: false,
  localMacId: "home",
  readiness: {
    kind: "available",
    macs: [{
      linkId: "office-link",
      name: "Office Mac",
      boardMacId: "office",
      missing: [],
      board: "reachable",
    }],
  },
  peers: {},
};

/** The browser runner supplies verified observations at the optional runtime boundary. */
export async function mockBoardSharing(
  page: Page, initial = linked,
  remoteLaunch?: (request: LaunchOnBoardMacRequest) => LaunchOnBoardMacAnswer,
  onActivate?: () => Promise<void>,
) {
  if (remoteLaunch) await page.exposeFunction("requestBoardFixtureLaunch", remoteLaunch);
  if (onActivate) await page.exposeFunction("commitBoardFixtureActivation", onActivate);
  let removedOffice = false;
  await page.route("**/graphql", async (route) => {
    const request = route.request().postDataJSON();
    if (request?.operationName === "RemoveBoardMac") {
      if (request.variables?.macId === "office") removedOffice = true;
      return route.fulfill({ json: { data: { remove_board_mac: true } } });
    }
    if (request?.operationName !== "LoadBoardSharingMacs") {
      return route.fallback();
    }
    return route.fulfill({ json: { data: { boardMacs: {
      __typename: "BoardMacsConnection",
      nodes: removedOffice ? [] : [{
        __typename: "BoardMacs",
        id: "office",
        name: "Office Mac",
        person: { __typename: "BoardPeople", id: "alice", name: "Alice" },
      }],
    } } } });
  });
  await wrapBrowserRuntime(page, `
let boardState = ${JSON.stringify(initial)};
const boardListeners = new Set();
function sendBoardState(next) {
  boardState = next;
  for (const listener of boardListeners) listener(next);
}
window.setBoardSyncPeerStatus = (peer) => sendBoardState({
  ...boardState,
  peers: peer ? { office: peer } : {},
  departedMacIds: peer ? [] : ["office"],
});
window.setBoardSyncState = (patch) => sendBoardState({ ...boardState, ...patch });
export function createBrowserRuntime(options) {
  return {
    ...originalBrowserRuntime(options),
    boardSharing: {
      subscribe(listener) {
        boardListeners.add(listener);
        listener(boardState);
        return () => boardListeners.delete(listener);
      },
      ${remoteLaunch ? "launchOnMac: async (request) => window.requestBoardFixtureLaunch(request)," : ""}
      async activate() {
        ${onActivate ? "await window.commitBoardFixtureActivation();" : ""}
        sendBoardState({ ...boardState, enabled: true });
      },
      previewJoin: async () => ({ people: [{ id: "alice", name: "Alice" }] }),
      join: async () => {
        sendBoardState({ ...boardState, enabled: true });
        return { backupPath: "/test-data/before-join.sqlite" };
      },
      leave: async () => sendBoardState({ ...boardState, enabled: false }),
      refresh: () => sendBoardState({ ...boardState, readiness: { kind: "available", macs: [] } }),
    },
  };
}
`);
}

export async function emitBoardPeerStatus(page: Page, status?: BoardPeerStatus) {
  await page.evaluate((peer) => {
    const runtime = window as Window & { setBoardSyncPeerStatus(status?: BoardPeerStatus): void };
    runtime.setBoardSyncPeerStatus(peer);
  }, status);
}

export async function expectBoardPeerNotices(page: Page) {
  const notice = page.getByRole("status", { name: "Board sync" });
  await expect(notice).toHaveText("");
  await emitBoardPeerStatus(page, { kind: "unreachable" });
  await expect(notice).toHaveText(/Office Mac is unreachable/);
  await emitBoardPeerStatus(page, { kind: "version", updateMacName: "Home Mac" });
  await expect(notice).toHaveText(/Update Ticketry on Home Mac/);
  await emitBoardPeerStatus(page, { kind: "unqualified" });
  await expect(notice).toHaveText(/Restore the full-access link to Office Mac/);
  await emitBoardPeerStatus(page, { kind: "protected" });
  await expect(notice).toHaveText(/Sync with Office Mac stopped to protect deleted work\. Remove Office Mac/);
  await emitBoardPeerStatus(page, { kind: "in-step" });
  await expect(notice).toHaveText("");
  await emitBoardPeerStatus(page, { kind: "unreachable" });
  await expect(notice).toHaveText(/Office Mac is unreachable/);
  await emitBoardPeerStatus(page);
  await expect(notice).toHaveText("");
}

/** Replace part of the published sharing status, such as the journal facts. */
export async function emitBoardSharingState(page: Page, patch: Partial<BoardSharingStatus>) {
  await page.evaluate((next) => {
    const runtime = window as Window & { setBoardSyncState(patch: Partial<BoardSharingStatus>): void };
    runtime.setBoardSyncState(next);
  }, patch);
}
