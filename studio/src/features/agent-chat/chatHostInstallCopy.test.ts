import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { everyInstallStatus, failedStatus, installStatus } from "../../test/chatHostInstallFixture";
import {
  chatHostAssetName,
  chatHostReleasePage,
  chatHostDownloadLabel,
  installCopyFor,
  installRefusalCopy,
} from "./chatHostInstallCopy";

const NEEDS_ACTION = new Set(["notInstalled", "updateNeeded", "damaged", "failed"]);

describe("chat host install copy (D-44, D-51, AC-14)", () => {
  it("gives every state and reason copy, and a next action where the person must act", () => {
    for (const status of everyInstallStatus()) {
      const copy = installCopyFor(status);
      const name = status.state === "failed" ? `failed:${status.reason}` : status.state;
      expect(copy.sentence, name).toBeTruthy();
      expect(copy.note, name).toBeTruthy();
      if (NEEDS_ACTION.has(status.state)) expect(copy.actions.length, name).toBeGreaterThan(0);
      if (status.state === "external") expect(copy.sentence).toContain("TICKETRY_T3_EXECUTABLE");
      else expect(copy.sentence, name).not.toContain("TICKETRY_T3_EXECUTABLE");
      // No reason code is ever shown.
      if (status.state === "failed") expect(copy.sentence, name).not.toContain(status.reason);
    }
  });

  it("writes the state table's sentences with the pin's version and sizes", () => {
    expect(installCopyFor(installStatus("notInstalled"))).toMatchObject({
      sentence: "Chat runs in T3 Code 0.1.14, a one-time 150 MB download from GitHub.",
      actions: [
        { command: "install", label: "Download chat host (150 MB)" },
        { command: "installFromFile", label: "Install from a file…" },
      ],
    });
    expect(installCopyFor(installStatus("notInstalled", { partialBytes: 58_100_000 })).sentence)
      .toBe("Download paused: 58.1 of 150.2 MB.");
    expect(installCopyFor(installStatus("notInstalled", { partialBytes: 150_212_345, complete: true })))
      .toMatchObject({
        sentence: "T3 Code 0.1.14 is downloaded but not installed yet.",
        actions: [{ command: "install", label: "Finish installing" }],
      });
    expect(installCopyFor(installStatus("updateNeeded")).actions[0].label).toBe("Download update (150 MB)");
    expect(installCopyFor(installStatus("downloading"))).toMatchObject({
      sentence: "Downloading chat host — 58.1 of 150.2 MB",
      progress: { percent: 39, valueText: "58.1 of 150.2 MB" },
      actions: [{ command: "cancel", label: "Cancel" }],
      note: "Downloading chat host — 39%",
    });
    // #13: the desktop sends Retrying once, so no count of seconds is shown
    // (it would never count down); the suffix counts retries.
    expect(installCopyFor(installStatus("retrying"))).toMatchObject({
      sentence: "Could not connect. Trying again shortly (retry 1 of 3).",
      note: "Trying again shortly",
    });
    expect(installCopyFor(installStatus("retrying", { reason: "lost", attempt: 3 })).sentence)
      .toBe("Connection lost. Trying again shortly (retry 2 of 3).");
    expect(installCopyFor(installStatus("unpacking")).sentence).toBe("Installing — 1,204 of 3,169 files");
    expect(installCopyFor(installStatus("verifying")).progress).toEqual({ percent: null, valueText: "Checking the download" });
    expect(installCopyFor(installStatus("damaged")).actions).toEqual([{ command: "reinstall", label: "Reinstall (150 MB)" }]);
    expect(installCopyFor(failedStatus("diskFull", { needed: 624_000_000, available: 120_000_000 })).sentence)
      .toBe("Not enough space: the chat host needs 624 MB free and this disk has 120 MB. Free some space, then Retry.");
    expect(installCopyFor(failedStatus("offline")).sentence).toContain(
      "Download t3-0.1.14-darwin-arm64.tar.gz from github.com/pingdotgg/t3code/releases/tag/v0.1.14 in a browser",
    );
    expect(installCopyFor(failedStatus("wrongFile", { partialBytes: 10 })).actions.map((action) => action.label))
      .toEqual(["Install from a file…", "Resume download"]);
  });

  it("states the size on every Download button (D-44)", () => {
    for (const status of everyInstallStatus()) {
      for (const action of installCopyFor(status).actions) {
        if (/^Download/.test(action.label)) expect(action.label).toMatch(/\(150 MB\)$/);
      }
    }
    expect(chatHostDownloadLabel(null)).toBe("Download chat host");
  });

  it("has a sentence for each refusal", () => {
    expect(installRefusalCopy("unsupported")).toBe("Chat needs macOS 14 or later.");
    expect(installRefusalCopy("external")).toBe("This build uses a chat host Ticketry does not manage.");
    expect(installRefusalCopy("notOwned")).toMatch(/^Another Ticketry window owns this data folder/);
    expect(installRefusalCopy("busy")).toBe("An install is already running.");
    expect(installRefusalCopy("attachedServer")).toBe("Chat runs in your own T3 Code, so Ticketry installs no chat host.");
  });

  it("gives an attached launch a sentence with no action, no size and no variable", () => {
    const copy = installCopyFor(installStatus("attached"));
    expect(copy).toMatchObject({ tone: "neutral", working: false, progress: null, actions: [] });
    expect(copy.sentence).toBe("Chat runs in your own T3 Code, so Ticketry installs no chat host.");
    expect(copy.sentence).not.toMatch(/MB|TICKETRY_T3_EXECUTABLE|Download/);
  });

  it("names the same release asset and page as config/t3-pin.json", () => {
    const pin = JSON.parse(readFileSync(resolve(__dirname, "../../../../config/t3-pin.json"), "utf8")) as {
      version: string;
      asset: { name: string; url: string };
    };
    expect(pin.asset.name).toBe(chatHostAssetName(pin.version));
    expect(pin.asset.url).toContain(chatHostReleasePage(pin.version).replace("/tag/", "/download/"));
  });

  // #9: live regions read `live`, which changes only with the state; the
  // running numbers after it stay on the page and the progressbar.
  it("gives each ticking state a stable live prefix of its sentence and note", () => {
    for (const [status, live] of [
      [installStatus("downloading"), "Downloading chat host"],
      [installStatus("downloading", { received: 60_000_000 }), "Downloading chat host"],
      [installStatus("unpacking"), "Installing"],
      [installStatus("unpacking", { files: 3000 }), "Installing"],
    ] as const) {
      const copy = installCopyFor(status);
      expect(copy.live).toBe(live);
      expect(copy.sentence.startsWith(live)).toBe(true);
      expect(copy.note.startsWith(live)).toBe(true);
    }
    for (const status of everyInstallStatus()) {
      if (status.state === "downloading" || status.state === "unpacking") continue;
      expect(installCopyFor(status).live, status.state).toBeNull();
    }
  });
});
