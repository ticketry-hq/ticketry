import { expect, test, type Page } from "@playwright/test";
import { emitBoardSharingState, mockBoardSharing } from "../board-sharing-support";
import { wrapBrowserRuntime } from "../browser-runtime-support";
import { openSettings } from "../settings-support";
import { featureSuite } from "./featureSuite";

async function boardSettings(page: Page) {
  await page.goto("/");
  const settings = await openSettings(page);
  await settings.getByRole("tab", { name: "Board sharing" }).click();
  return settings;
}

// The Rust board_sync_tracer suite checks durable replication, journal reclamation,
// and Workflow handoff and replacement through the injected Board port.
featureSuite("board-sharing", { isolation: "case" }, () => {
  test("starts off and explains unavailable T3 verification", { tag: "@case-board-sharing-unavailable" }, async ({ page }) => {
    const settings = await boardSettings(page);
    await expect(settings.getByText("Sharing is off for this Mac.")).toBeVisible();
    await expect(settings.getByText(/can’t verify T3 Code links/)).toBeVisible();
    await expect(settings.getByRole("switch", { name: "Share this board" })).toHaveCount(0);
  });

  test("shows local T3 facts after retry without offering sharing actions", { tag: "@case-board-sharing-local-readiness" }, async ({ page }) => {
    await wrapBrowserRuntime(page, `
export function createBrowserRuntime(options) {
  return {
    ...originalBrowserRuntime(options),
    async readBoardSharingStatus() {
      if (!window.__boardLocalReady) throw new Error("Local T3 Code unavailable");
      return {
        enabled: false,
        peers: {},
        readiness: {
          kind: "available",
          localMissing: ["linked-environments"],
          macs: [{ linkId: "office-link", name: "Office Mac", board: "unchecked", missing: [] }],
        },
      };
    },
  };
}
`);
    const settings = await boardSettings(page);
    const retry = settings.getByRole("button", { name: "Retry" });
    await expect(retry).toBeVisible();
    await page.evaluate(() => Object.assign(window, { __boardLocalReady: true }));
    await retry.click();
    await expect(settings.getByText(/Turn on Linked environments/)).toBeVisible();
    await expect(settings.getByRole("region", { name: "Office Mac" })).toBeVisible();
    await expect(settings.getByRole("switch", { name: "Share this board" })).toHaveCount(0);
    await expect(settings.getByRole("button", { name: /Join board/ })).toHaveCount(0);
  });

  test("activates through the available desktop action and keeps connected leave hidden", { tag: "@case-board-sharing-local-activation" }, async ({ page }) => {
    await wrapBrowserRuntime(page, `
let publish;
const readiness = { kind: "available", activationReady: true, localMissing: [], macs: [] };
const state = { enabled: false, peers: {}, readiness };
export function createBrowserRuntime(options) {
  return {
    ...originalBrowserRuntime(options),
    readBoardSharingStatus: async () => state,
    boardSharing: {
      subscribe(listener) {
        publish = listener;
        listener(state);
        return () => {};
      },
      async activate() {
        publish({ ...state, enabled: true, localMacId: "local" });
      },
    },
  };
}
`);
    const settings = await boardSettings(page);
    await settings.getByRole("switch", { name: "Share this board" }).click();
    const confirmation = settings.getByRole("form", { name: "Turn sharing on" });
    await confirmation.getByRole("textbox", { name: "Name" }).fill("Alice");
    await confirmation.getByRole("button", { name: "Turn sharing on" }).click();
    await expect(settings.getByText("Sharing is on for this Mac.")).toBeVisible();
    await expect(settings.getByRole("switch", { name: "Share this board" })).toHaveCount(0);
  });

  test("preserves the local board and retries an unconfirmed number return after reload", { tag: "@case-board-sharing-local-leave" }, async ({ page }) => {
    await wrapBrowserRuntime(page, `
let publish;
const readiness = { kind: "available", activationReady: true, localMissing: [], macs: [] };
const state = () => {
  const leaveNumberReturn = localStorage.getItem("board-test-number-return");
  return leaveNumberReturn
    ? { enabled: false, needsFreshEnrollment: true, leaveNumberReturn, peers: {}, readiness }
    : { enabled: true, localMacId: "local", peers: {}, readiness };
};
export function createBrowserRuntime(options) {
  return {
    ...originalBrowserRuntime(options),
    boardSharing: {
      subscribe(listener) {
        publish = listener;
        listener(state());
        return () => {};
      },
      async leave(retryNumberReturn) {
        const numberReturn = retryNumberReturn ? "returned" : "unconfirmed";
        localStorage.setItem("board-test-number-return", numberReturn);
        publish(state());
        return { numberReturn };
      },
    },
  };
}
`);
    const settings = await boardSettings(page);
    await settings.getByRole("switch", { name: "Share this board" }).click();
    const confirmation = settings.getByRole("form", { name: "Turn sharing off" });
    await expect(confirmation.getByText(/This Mac keeps its copy/)).toBeVisible();
    await confirmation.getByRole("button", { name: "Turn sharing off" }).click();
    await expect(settings.getByText(/couldn’t confirm whether unused ticket numbers were returned/)).toBeVisible();
    await expect(settings.getByText("Sharing is off for this Mac.")).toBeVisible();
    const reopened = await boardSettings(page);
    await expect(reopened.getByText("Sharing is off for this Mac.")).toBeVisible();
    await expect(reopened.getByText(/couldn’t confirm whether unused ticket numbers were returned/)).toBeVisible();
    await reopened.getByRole("button", { name: "Retry number return" }).click();
    await expect(reopened.getByText(/Unused ticket numbers were returned to the shared board/)).toBeFocused();
    await expect(reopened.getByText("Sharing is off for this Mac.")).toBeVisible();
  });

  test("names the linked Mac and its missing requirements before activation", { tag: "@case-board-sharing-readiness" }, async ({ page }) => {
    await mockBoardSharing(page, {
      enabled: false,
      localMacId: "home",
      readiness: { kind: "available", macs: [{
        linkId: "office-link",
        boardMacId: "office",
        name: "Office Mac",
        board: "reachable",
        missing: ["linked-environments", "outbound-full-access", "inbound-full-access", "preview-tunnel", "pairing-permissions"],
        checkedOnMac: true,
      }] },
      peers: {},
    });
    const settings = await boardSettings(page);
    const office = settings.getByRole("region", { name: "Office Mac" });
    await expect(office.getByText(/Linked environments/)).toBeVisible();
    await expect(office.getByText(/Give this Mac a full-access link/)).toBeVisible();
    await expect(office.getByText(/full-access link back to this Mac/)).toBeVisible();
    await expect(office.getByText(/preview tunnel/)).toBeVisible();
    await expect(office.getByText(/new pairing link/)).toBeVisible();
    await expect(office.getByRole("button", { name: /Join board/ })).toHaveCount(0);
    const sharingSwitch = settings.getByRole("switch", { name: "Share this board" });
    await expect(sharingSwitch).not.toBeChecked();
    await sharingSwitch.press("Space");
    const confirm = settings.getByRole("form", { name: "Turn sharing on" });
    await confirm.getByRole("textbox", { name: "Name" }).fill("Alice");
    await confirm.getByRole("button", { name: "Turn sharing on" }).click();
    await expect(sharingSwitch).toBeChecked();
    await expect(office.getByText("On this board · Alice")).toBeVisible();
  });

  test("refuses a join with a plain reason when the other Mac is unreachable or not sharing", { tag: "@case-board-sharing-join-refused" }, async ({ page }) => {
    // The sentences are the desktop join_refusal reasons (board_join_refusal.rs).
    await wrapBrowserRuntime(page, `
const unreachable = "Ticketry can’t reach the other Mac. Check that it is awake and Ticketry is open there, then try again.";
const notSharing = "The other Mac isn’t sharing its board right now. Open Ticketry there and turn on Board sharing, then try again.";
const state = {
  enabled: false,
  localMacId: "here",
  peers: {},
  readiness: { kind: "available", macs: [
    { linkId: "office-link", boardMacId: "office", name: "Office Mac", board: "reachable", missing: [] },
    { linkId: "studio-link", boardMacId: "studio", name: "Studio Mac", board: "reachable", missing: [] },
    { linkId: "home-link", boardMacId: "home", name: "Home Mac", board: "sharing-off", missing: [] },
  ] },
};
export function createBrowserRuntime(options) {
  return {
    ...originalBrowserRuntime(options),
    boardSharing: {
      subscribe(listener) {
        listener(state);
        return () => {};
      },
      async previewJoin(linkId) {
        throw new Error(linkId === "office-link" ? unreachable : notSharing);
      },
      async join() {
        throw new Error("join must not run after a refused preview");
      },
    },
  };
}
`);
    const settings = await boardSettings(page);
    await settings.getByRole("button", { name: "Join board on Office Mac" }).click();
    await expect(settings.getByText(/Ticketry can’t reach the other Mac\. Check that it is awake/)).toBeVisible();
    await expect(settings.getByRole("form", { name: "Join board" })).toHaveCount(0);
    await settings.getByRole("button", { name: "Join board on Studio Mac" }).click();
    await expect(settings.getByText(/The other Mac isn’t sharing its board right now\. Open Ticketry there/)).toBeVisible();
    await expect(settings.getByText(/Ticketry can’t reach the other Mac/)).toHaveCount(0);
    await expect(settings.getByRole("form", { name: "Join board" })).toHaveCount(0);
    const home = settings.getByRole("region", { name: "Home Mac" });
    await expect(home.getByText("Turn on Board sharing in Ticketry on Home Mac.")).toBeVisible();
    await expect(home.getByRole("button", { name: /Join board/ })).toHaveCount(0);
  });

  test("keeps the Join form and Person when local work refuses the join, then joins on retry", { tag: "@case-board-sharing-join-refused-local-work" }, async ({ page }) => {
    // The sentence is BoardJoinRefusal::LiveRun, mapped by the desktop join_failure (board_join_refusal.rs).
    await wrapBrowserRuntime(page, `
const liveRun = "End live runs on this Mac before joining a board.";
let attempts = 0;
const state = {
  enabled: false,
  localMacId: "here",
  peers: {},
  readiness: { kind: "available", macs: [
    { linkId: "office-link", boardMacId: "office", name: "Office Mac", board: "reachable", missing: [] },
  ] },
};
export function createBrowserRuntime(options) {
  return {
    ...originalBrowserRuntime(options),
    boardSharing: {
      subscribe(listener) {
        listener(state);
        return () => {};
      },
      previewJoin: async () => ({ people: [{ id: "alice", name: "Alice" }] }),
      async join(linkId, person) {
        attempts += 1;
        if (attempts === 1) throw new Error(liveRun);
        if (linkId !== "office-link" || person.kind !== "existing" || person.id !== "alice") {
          throw new Error("the retry must keep the chosen Person");
        }
        return { backupPath: "/test-data/before-join.sqlite" };
      },
    },
  };
}
`);
    const settings = await boardSettings(page);
    await settings.getByRole("button", { name: "Join board on Office Mac" }).click();
    const join = settings.getByRole("form", { name: "Join board" });
    const person = join.getByRole("combobox", { name: "Person on this board" });
    await person.selectOption("alice");
    await join.getByRole("button", { name: "Join board" }).click();
    await expect(settings.getByRole("alert")).toHaveText("End live runs on this Mac before joining a board.");
    await expect(page.getByText(/Custom Error/)).toHaveCount(0);
    await expect(join).toBeVisible();
    await expect(person).toHaveValue("alice");
    await expect(join.getByRole("button", { name: "Join board" })).toBeEnabled();
    await expect(settings.getByText("/test-data/before-join.sqlite")).toHaveCount(0);
    await join.getByRole("button", { name: "Join board" }).click();
    await expect(settings.getByText("/test-data/before-join.sqlite")).toBeVisible();
    await expect(settings.getByRole("alert")).toHaveCount(0);
  });

  test("points to Chat devices when this Mac is not using My T3 Code", { tag: "@case-board-sharing-not-my-t3-code" }, async ({ page }) => {
    await wrapBrowserRuntime(page, `
const state = { enabled: false, peers: {}, readiness: { kind: "not-my-t3-code" } };
export function createBrowserRuntime(options) {
  return {
    ...originalBrowserRuntime(options),
    boardSharing: {
      subscribe(listener) {
        listener(state);
        return () => {};
      },
      async activate() { throw new Error("activation must not be offered"); },
      previewJoin: async () => ({ people: [] }),
      join: async () => ({ backupPath: "" }),
    },
  };
}
`);
    const settings = await boardSettings(page);
    await expect(settings.getByText("Sharing is off for this Mac.")).toBeVisible();
    await expect(settings.getByText(
      "Set this Mac’s My T3 Code connection as the default under Conversations → Chat devices.",
      { exact: true },
    )).toBeVisible();
    await expect(settings.getByRole("switch", { name: "Share this board" })).toHaveCount(0);
    await expect(settings.getByRole("button", { name: /Join board|Check board/ })).toHaveCount(0);
    await expect(settings.getByText(/Link another Mac/)).toHaveCount(0);
  });

  test("asks for another linked Mac when T3 Code has none, with sharing off or on", { tag: "@case-board-sharing-no-linked-mac" }, async ({ page }) => {
    await wrapBrowserRuntime(page, `
let publish;
const readiness = { kind: "available", activationReady: true, localMissing: [], macs: [] };
const state = { enabled: false, peers: {}, readiness };
export function createBrowserRuntime(options) {
  return {
    ...originalBrowserRuntime(options),
    boardSharing: {
      subscribe(listener) {
        publish = listener;
        listener(state);
        return () => {};
      },
      async activate() {
        publish({ ...state, enabled: true, localMacId: "local" });
      },
      previewJoin: async () => ({ people: [] }),
      join: async () => ({ backupPath: "" }),
      leave: async () => ({ numberReturn: "not-connected" }),
    },
  };
}
`);
    const settings = await boardSettings(page);
    const empty = settings.getByText("Link another Mac through Linked environments in T3 Code.", { exact: true });
    await expect(settings.getByText("Sharing is off for this Mac.")).toBeVisible();
    await expect(empty).toBeVisible();
    await expect(settings.getByRole("button", { name: /Join board|Check board/ })).toHaveCount(0);
    await settings.getByRole("switch", { name: "Share this board" }).click();
    const confirmation = settings.getByRole("form", { name: "Turn sharing on" });
    await confirmation.getByRole("textbox", { name: "Name" }).fill("Alice");
    await confirmation.getByRole("button", { name: "Turn sharing on" }).click();
    await expect(settings.getByText("Sharing is on for this Mac.")).toBeVisible();
    await expect(empty).toBeVisible();
    await expect(settings.getByRole("button", { name: /Join board|Check board|Remove/ })).toHaveCount(0);
  });

  test("lists what each linked Mac reported and marks a Mac it couldn’t ask as not checked",{ tag: "@case-board-sharing-peer-readiness" }, async ({ page }) => {
    await mockBoardSharing(page, {
      enabled: true,
      localMacId: "home",
      readiness: {
        kind: "available",
        activationReady: true,
        localMissing: ["preview-tunnel"],
        macs: [{
          linkId: "office-link",
          boardMacId: "office",
          name: "Office Mac",
          board: "reachable",
          missing: ["inbound-full-access", "preview-tunnel"],
          checkedOnMac: true,
        }, {
          linkId: "studio-link",
          name: "Studio Mac",
          board: "reachable",
          missing: [],
          checkedOnMac: false,
        }, {
          linkId: "laptop-link",
          boardMacId: "laptop",
          name: "Laptop",
          board: "reachable",
          missing: ["preview-tunnel"],
          checkedOnMac: false,
        }, {
          linkId: "desk-link",
          boardMacId: "desk",
          name: "Desk Mac",
          board: "reachable",
          missing: ["inbound-full-access"],
          checkedOnMac: false,
        }],
      },
      peers: {},
    });
    const settings = await boardSettings(page);
    await expect(settings.getByText("Enable the preview tunnel in T3 Code on this Mac.")).toBeVisible();
    const office = settings.getByRole("region", { name: "Office Mac" });
    await expect(office.getByText("On Office Mac, give T3 Code a full-access link back to this Mac.")).toBeVisible();
    await expect(office.getByText("On Office Mac, enable the preview tunnel in T3 Code.")).toBeVisible();
    await expect(office.getByText(/Not checked/)).toHaveCount(0);
    const studio = settings.getByRole("region", { name: "Studio Mac" });
    await expect(studio.getByText("Not checked on Studio Mac: its full-access link back to this Mac and its preview tunnel.")).toBeVisible();
    await expect(studio.getByRole("listitem")).toHaveCount(1);
    await expect(studio.getByRole("button", { name: "Join board on Studio Mac" })).toBeVisible();
    const laptop = settings.getByRole("region", { name: "Laptop" });
    await expect(laptop.getByRole("listitem")).toHaveText([
      "On Laptop, enable the preview tunnel in T3 Code.",
      "Not checked on Laptop: its full-access link back to this Mac.",
    ]);
    // The link back was reported but the tunnel switch was not: only the tunnel stays unknown.
    await expect(settings.getByRole("region", { name: "Desk Mac" }).getByRole("listitem")).toHaveText([
      "On Desk Mac, give T3 Code a full-access link back to this Mac.",
      "Not checked on Desk Mac: its preview tunnel.",
    ]);
  });

  test("joins from a verified Mac and confirms removal and leaving", { tag: "@case-board-sharing-join" }, async ({ page }) => {
    await mockBoardSharing(page);
    const settings = await boardSettings(page);
    await settings.getByRole("button", { name: "Join board on Office Mac" }).click();
    const join = settings.getByRole("form", { name: "Join board" });
    await expect(join.getByText(/board will be replaced/)).toBeVisible();
    await join.getByRole("button", { name: "Cancel" }).click();
    await expect(join).toHaveCount(0);
    await settings.getByRole("button", { name: "Join board on Office Mac" }).click();
    await join.getByRole("combobox", { name: "Person on this board" }).selectOption("alice");
    await join.getByRole("button", { name: "Join board" }).click();
    await expect(settings.getByText("/test-data/before-join.sqlite")).toBeVisible();
    await expect(settings.getByText(/Choose Module folders/)).toBeVisible();
    await settings.getByRole("button", { name: "Remove Office Mac" }).click();
    const remove = settings.getByRole("form", { name: "Remove Mac" });
    await expect(remove.getByText(/will no longer sync/)).toBeVisible();
    await remove.getByRole("button", { name: "Remove Mac" }).click();
    await expect(settings.getByRole("button", { name: "Remove Office Mac" })).toHaveCount(0);
    await settings.getByRole("switch", { name: "Share this board" }).click();
    const leave = settings.getByRole("form", { name: "Turn sharing off" });
    await expect(leave.getByText(/keeps its copy/)).toBeVisible();
    await leave.getByRole("button", { name: "Turn sharing off" }).click();
    await expect(settings.getByText("Sharing is off for this Mac.")).toBeVisible();
  });

  test("names the join source, an expired join, kept history and a Mac stopped to protect deleted work", { tag: "@case-board-sharing-journal-notices" }, async ({ page }) => {
    await mockBoardSharing(page, {
      enabled: true,
      localMacId: "home",
      readiness: { kind: "available", macs: [{ linkId: "office-link", name: "Office Mac", boardMacId: "office", missing: [], board: "reachable" }] },
      peers: { office: { kind: "unreachable" } },
      journal: { join: { sourceMacId: "office", state: "finishing" }, historyKeptFor: [] },
    });
    const settings = await boardSettings(page);
    const history = settings.getByRole("status", { name: "Board history" });
    const finishing = "Finish joining through Office Mac. Keep Ticketry open on Office Mac until this Mac catches up.";
    await expect(history).toHaveText(finishing);
    await expect(page.getByRole("status", { name: "Board sync" })).toContainText(finishing);

    await emitBoardSharingState(page, {
      peers: { office: { kind: "protected" } },
      journal: { historyKeptFor: [{ macId: "office", reason: "catching-up" }] },
    });
    await expect(history).toHaveText("History kept for Office Mac until it catches up.");
    await expect(settings.getByRole("region", { name: "Office Mac" }).getByText(
      "Sync with Office Mac stopped to protect deleted work. Remove Office Mac, then join the board again from Office Mac.",
    )).toBeVisible();
    await expect(settings.getByRole("button", { name: "Remove Office Mac" })).toBeVisible();

    await emitBoardSharingState(page, {
      enabled: false,
      needsFreshEnrollment: true,
      peers: {},
      journal: { join: { sourceMacId: "office", state: "expired" }, historyKeptFor: [] },
    });
    await expect(history).toHaveText("This join expired. Join the board again.");
    await expect(settings.getByText("Check a linked Mac to join its board again.")).toHaveCount(0);
    await expect(settings.getByRole("button", { name: "Join board on Office Mac" })).toBeVisible();
  });
});
