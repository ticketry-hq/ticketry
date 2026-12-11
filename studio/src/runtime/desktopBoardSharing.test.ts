import { expect, it, vi } from "vitest";
import { desktopBoardSharing } from "./desktopBoardSharing";

it("forwards the same destination, issue, and operation identity for a Board launch retry", async () => {
  const answer = { kind: "launched", host: "terminal", runId: "run-one" };
  const invoke = vi.fn().mockRejectedValueOnce("Connection lost").mockResolvedValue(answer);
  const { boardSharing } = desktopBoardSharing(invoke);
  const request = { boardMacId: "office", issueId: "ticket", requestId: "operation" };
  await expect(boardSharing.launchOnMac?.(request)).rejects.toThrow("Connection lost");
  await expect(boardSharing.launchOnMac?.(request)).resolves.toEqual(answer);
  expect(invoke.mock.calls).toEqual([
    ["desktop_launch_on_board_mac", request],
    ["desktop_launch_on_board_mac", request],
  ]);
});

it.each([
  null,
  { kind: "launched", host: "wrong", runId: "run" },
  { kind: "launched", host: "terminal", runId: " " },
  { kind: "refused", code: "remote_launch_peer_unavailable" },
])("rejects an ambiguous native launch response %j instead of reporting success", async (answer) => {
  const invoke = vi.fn().mockResolvedValue(answer);
  const { boardSharing } = desktopBoardSharing(invoke);
  await expect(boardSharing.launchOnMac?.({ boardMacId: "office", issueId: "ticket", requestId: "op" }))
    .rejects.toThrow("unreadable Board launch result");
});

function nativeStatus(checkedOnMac: unknown) {
  return {
    enabled: true, localMacId: "home", departedMacIds: [], peers: {},
    readiness: {
      kind: "available", activationReady: true, localMissing: ["preview-tunnel"],
      macs: [{
        linkId: "office-link", boardMacId: "office", name: "Office Mac", board: "reachable",
        missing: ["inbound-full-access", "preview-tunnel"], checkedOnMac,
      }],
    },
  };
}

it("keeps each Mac's own report and whether it was checked there", async () => {
  const { readBoardSharingStatus } = desktopBoardSharing(vi.fn().mockResolvedValue(nativeStatus(false)));
  const status = await readBoardSharingStatus();
  expect(status.readiness).toEqual(nativeStatus(false).readiness);
});

it("rejects a readiness read whose checked flag is unreadable", async () => {
  const { readBoardSharingStatus } = desktopBoardSharing(vi.fn().mockResolvedValue(nativeStatus("yes")));
  await expect(readBoardSharingStatus()).rejects.toThrow("unreadable Board sharing status");
});

it("re-reads the status for each live subscriber when asked to refresh", async () => {
  const invoke = vi.fn().mockResolvedValue({ ...nativeStatus(true), readiness: { kind: "unavailable" } });
  const { boardSharing } = desktopBoardSharing(invoke);
  const listener = vi.fn();
  const stop = boardSharing.subscribe?.(listener);
  await vi.waitFor(() => expect(listener).toHaveBeenCalledOnce());
  boardSharing.refresh?.();
  await vi.waitFor(() => expect(listener).toHaveBeenCalledTimes(2));
  stop?.();
  boardSharing.refresh?.();
  await Promise.resolve();
  expect(invoke).toHaveBeenCalledTimes(2);
});

it("keeps the journal's join and history facts and a protected peer", async () => {
  const journal = { join: { sourceMacId: "office", state: "finishing" }, historyKeptFor: [{ macId: "laptop", reason: "removed" }] };
  const native = { ...nativeStatus(true), peers: { laptop: { kind: "protected" } }, journal };
  const { readBoardSharingStatus } = desktopBoardSharing(vi.fn().mockResolvedValue(native));
  const status = await readBoardSharingStatus();
  expect(status.journal).toEqual(journal);
  expect(status.peers).toEqual({ laptop: { kind: "protected" } });
});

it.each([
  { historyKeptFor: "laptop" },
  { historyKeptFor: ["laptop"] },
  { historyKeptFor: [{ macId: "laptop", reason: "gone" }] },
  { historyKeptFor: [], join: { sourceMacId: "office", state: "done" } },
  { historyKeptFor: [], join: { state: "expired" } },
])("rejects unreadable journal facts %j", async (journal) => {
  const { readBoardSharingStatus } = desktopBoardSharing(vi.fn().mockResolvedValue({ ...nativeStatus(true), journal }));
  await expect(readBoardSharingStatus()).rejects.toThrow("unreadable Board sharing status");
});
