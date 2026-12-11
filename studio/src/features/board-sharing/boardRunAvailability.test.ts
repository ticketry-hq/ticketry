import { describe, expect, it } from "vitest";
import type { BoardSharingStatus } from "../../runtime/boardSharing";
import { boardRunAvailability, type BoardRunFacts } from "./boardRunAvailability";
import { boardRunDestinationLabel, otherBoardMacs } from "./boardRunDestinations";

const ready: BoardRunFacts = {
  name: "Mac mini",
  peer: { kind: "in-step", acceptsRemoteLaunches: true },
  linkMissing: [],
  boardLinkRunning: true,
  folder: "present",
};
const check = (facts: Partial<BoardRunFacts>) => boardRunAvailability({ ...ready, ...facts });
const attention = (reason: string) => ({ kind: "blocked", tone: "attention", reason });
const checking = (reason: string) => ({ kind: "blocked", tone: "checking", reason });

describe("Board run availability", () => {
  it("is eligible when the Mac is in step, accepts launches and has the Module folder", () => {
    expect(check({})).toEqual({ kind: "eligible" });
  });

  it("waits while no sync status for the Mac has been read", () => {
    expect(check({ peer: undefined })).toEqual(checking("Checking Mac mini…"));
  });

  it("names an unreachable Mac, and this Mac's chat device when its own Board link is not running", () => {
    expect(check({ peer: { kind: "unreachable", acceptsRemoteLaunches: true } }))
      .toEqual(attention("Mac mini is unreachable. Check that Ticketry is running there."));
    expect(check({ peer: { kind: "unreachable" }, boardLinkRunning: false })).toEqual(attention(
      "Can’t reach Mac mini. Check that Ticketry is running there and that this Mac’s default chat device is My T3 Code (Conversations → Chat devices).",
    ));
  });

  it("names the Mac to update and the link to restore", () => {
    expect(check({ peer: { kind: "version", updateMacName: "MacBook" } }))
      .toEqual(attention("Board sync is paused. Update Ticketry on MacBook."));
    expect(check({ peer: { kind: "unqualified" } }))
      .toEqual(attention("Restore the full-access link to Mac mini in T3 Code."));
  });

  it("refuses a Mac whose sync stopped to protect deleted work", () => {
    expect(check({ peer: { kind: "protected" } })).toEqual(attention(
      "Sync with Mac mini stopped to protect deleted work. Remove Mac mini, then join the board again from Mac mini.",
    ));
  });

  it("gives the first T3 link fix this Mac reports", () => {
    expect(check({ linkMissing: ["outbound-full-access", "preview-tunnel"] }))
      .toEqual(attention("Give this Mac a full-access link to Mac mini in T3 Code."));
  });

  it("asks for launch consent on the other Mac, and waits while its choice is unknown", () => {
    expect(check({ peer: { kind: "in-step", acceptsRemoteLaunches: false }, folder: "absent" })).toEqual(attention(
      "Mac mini doesn’t accept launches. Turn on Accept launches from other machines in Settings on Mac mini.",
    ));
    expect(check({ peer: { kind: "in-step" } }))
      .toEqual(checking("Waiting for Mac mini to report whether it accepts launches."));
  });

  it("reports each Module folder fact", () => {
    expect(check({ folder: "absent" })).toEqual(attention(
      "No folder for this Module on Mac mini. Choose one in Module Manager on Mac mini.",
    ));
    expect(check({ folder: "loading" })).toEqual(checking("Checking Mac mini…"));
    expect(check({ folder: "failed" }))
      .toEqual(attention("Couldn’t check Mac mini’s Module folders. Open this menu again to retry."));
    expect(check({ folder: "no-module" })).toEqual(attention("Put this ticket in a Module to run it on Mac mini."));
  });
});

describe("Other Board Macs", () => {
  const state: BoardSharingStatus = {
    enabled: true,
    localMacId: "home",
    departedMacIds: ["gone"],
    readiness: { kind: "available", macs: [
      { linkId: "l1", boardMacId: "mini", name: "Mac mini (T3)", missing: [], board: "reachable" },
      { linkId: "l2", boardMacId: "studio", name: "Studio Mac", missing: [], board: "reachable" },
      { linkId: "l3", name: "Unmatched", missing: [], board: "unchecked" },
    ] },
    peers: {},
  };

  it("lists the roster without this Mac or departed Macs, adding linked Board Macs the roster lacks", () => {
    expect(otherBoardMacs(state, [
      { id: "home", name: "MacBook" }, { id: "mini", name: "Mac mini" }, { id: "gone", name: "Old Mac" },
    ])).toEqual([{ macId: "mini", name: "Mac mini" }, { macId: "studio", name: "Studio Mac" }]);
  });

  it("lists roster Macs while this Mac's T3 link readiness is unavailable", () => {
    expect(otherBoardMacs({ ...state, readiness: { kind: "unavailable" } }, [{ id: "mini", name: "Mac mini" }]))
      .toEqual([{ macId: "mini", name: "Mac mini" }]);
  });

  it("uses short identities for duplicate labels and full IDs if their suffixes match", () => {
    const macs = otherBoardMacs({ ...state, readiness: { kind: "unavailable" } }, [
      { id: "home", name: "Unique Mac" },
      { id: "gone", name: "Unique Mac" },
      { id: "unique", name: "Unique Mac" },
      { id: "10000000-0000-0000-0000-000011111111", name: "Office Mac" },
      { id: "20000000-0000-0000-0000-000022222222", name: "Office Mac" },
      { id: "30000000-0000-0000-0000-000022222222", name: "Office Mac" },
    ]);

    expect(macs.map(boardRunDestinationLabel)).toEqual([
      "Unique Mac",
      "Office Mac · 11111111",
      "Office Mac · 20000000-0000-0000-0000-000022222222",
      "Office Mac · 30000000-0000-0000-0000-000022222222",
    ]);
  });
});
