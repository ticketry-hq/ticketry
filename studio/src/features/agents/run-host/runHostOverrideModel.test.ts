import { describe, expect, it } from "vitest";
import { installStatus } from "../../../test/chatHostInstallFixture";
import {
  CHAT_HOST_DOWN_NOTE,
  CHAT_HOST_STARTING_NOTE,
  runHostOverrideFor,
  T3_CODE_CONNECTING_NOTE,
  T3_CODE_DOWN_NOTE,
  T3_CODE_SERVER_CHANGED_NOTE,
  T3_CODE_SIGN_IN_NOTE,
  type RunHostOverrideSources,
} from "./runHostOverrideModel";

const desktop: RunHostOverrideSources = {
  browser: false,
  chatBuild: true,
  hostState: "ready",
  defaultHost: "terminal",
  installRuntime: true,
  install: installStatus("installed"),
};

describe("per-run host override", () => {
  it("is offered on desktop with a chat host and marks the stored default", () => {
    expect(runHostOverrideFor(desktop))
      .toEqual({ offered: true, defaultHost: "terminal", chatNote: null });
    expect(runHostOverrideFor({ ...desktop, defaultHost: "t3_thread" }))
      .toMatchObject({ offered: true, defaultHost: "t3_thread" });
  });

  it("stays offered with no default mark while the default loads or after a failed read", () => {
    expect(runHostOverrideFor({ ...desktop, defaultHost: undefined }))
      .toEqual({ offered: true, defaultHost: null, chatNote: null });
  });

  it("is never offered in the browser, without chat, or with no chat host installed", () => {
    expect(runHostOverrideFor({ ...desktop, browser: true })).toEqual({ offered: false });
    expect(runHostOverrideFor({ ...desktop, chatBuild: false })).toEqual({ offered: false });
    expect(runHostOverrideFor({ ...desktop, hostState: "off" })).toEqual({ offered: false });
  });

  it("says why Chat cannot be chosen when the host is not Ready, and lets Rust decide when unheard", () => {
    expect(runHostOverrideFor({ ...desktop, hostState: "starting" }))
      .toMatchObject({ chatNote: CHAT_HOST_STARTING_NOTE });
    for (const hostState of ["unreachable", "failed", "versionMismatch"] as const) {
      expect(runHostOverrideFor({ ...desktop, hostState }))
        .toMatchObject({ chatNote: CHAT_HOST_DOWN_NOTE });
    }
    expect(runHostOverrideFor({ ...desktop, hostState: "unknown" }))
      .toMatchObject({ chatNote: null });
  });

  // D-46: with no chat host installed the Run item stays a plain Run item.
  // The desktop never publishes Off for a missing host (it reads unknown),
  // so the install status decides.
  it.each(["notInstalled", "unsupported", "damaged", "checking", "downloading", "failed", "updateNeeded"] as const)(
    "is not offered while the install is %s, whatever the host status",
    (state) => {
      for (const hostState of ["unknown", "ready"] as const) {
        expect(runHostOverrideFor({ ...desktop, hostState, install: installStatus(state) }))
          .toEqual({ offered: false });
      }
    },
  );

  it("is not offered before the install status is read, and is for an external host", () => {
    expect(runHostOverrideFor({ ...desktop, hostState: "unknown", install: null }))
      .toEqual({ offered: false });
    expect(runHostOverrideFor({ ...desktop, install: installStatus("external") }))
      .toMatchObject({ offered: true });
    // A desktop build without install commands keeps Phase 3's rule.
    expect(runHostOverrideFor({ ...desktop, installRuntime: false, install: null }))
      .toMatchObject({ offered: true });
  });

  describe("in an attached launch (the person's own T3 Code)", () => {
    const attached = { ...desktop, install: installStatus("attached") };

    it("offers Chat with nothing installed, whatever the install would have said", () => {
      expect(runHostOverrideFor(attached)).toEqual({ offered: true, defaultHost: "terminal", chatNote: null });
      expect(runHostOverrideFor({ ...attached, hostState: "unknown" })).toMatchObject({ offered: true, chatNote: null });
    });

    it("names T3 Code, never the chat host, when T3 Code is not Ready", () => {
      expect(runHostOverrideFor({ ...attached, hostState: "unreachable" }))
        .toMatchObject({ chatNote: T3_CODE_DOWN_NOTE });
      expect(runHostOverrideFor({ ...attached, hostState: "starting" }))
        .toMatchObject({ chatNote: T3_CODE_CONNECTING_NOTE });
      expect(runHostOverrideFor({ ...attached, hostState: "failed", hostReason: "signInExpired" }))
        .toMatchObject({ chatNote: T3_CODE_SIGN_IN_NOTE });
      expect(runHostOverrideFor({ ...attached, hostState: "failed", hostReason: "serverChanged" }))
        .toMatchObject({ chatNote: T3_CODE_SERVER_CHANGED_NOTE });
      expect(runHostOverrideFor({ ...attached, hostState: "failed", hostReason: "gaveUp" }))
        .toMatchObject({ chatNote: T3_CODE_DOWN_NOTE });
    });

    it("keeps the built-in notes for the built-in host", () => {
      expect(runHostOverrideFor({ ...desktop, hostState: "failed", hostReason: "signInExpired" }))
        .toMatchObject({ chatNote: CHAT_HOST_DOWN_NOTE });
    });
  });
});
