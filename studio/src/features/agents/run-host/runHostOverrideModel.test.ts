import { describe, expect, it } from "vitest";
import {
  CHAT_HOST_DOWN_NOTE,
  CHAT_HOST_STARTING_NOTE,
  runHostOverrideFor,
  type RunHostOverrideSources,
} from "./runHostOverrideModel";

const desktop: RunHostOverrideSources = {
  browser: false,
  chatBuild: true,
  hostState: "ready",
  defaultHost: "terminal",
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
});
