import { describe, expect, it } from "vitest";
import { decodeInstantLaunchSettings } from "./instantLaunchSettings";

describe("decodeInstantLaunchSettings", () => {
  it("reads a row saved before the default host existed as Terminal", () => {
    expect(decodeInstantLaunchSettings({ initial_prompt: "Be brief.", auto_close: true }))
      .toEqual({ initialPrompt: "Be brief.", autoClose: true, defaultHost: "terminal" });
  });

  it("reads a Chat default", () => {
    expect(decodeInstantLaunchSettings({
      initial_prompt: "",
      auto_close: false,
      default_host: "t3_thread",
    }).defaultHost).toBe("t3_thread");
  });

  it("reads an unknown host, or no row at all, as Terminal", () => {
    expect(decodeInstantLaunchSettings({ default_host: "chat" }).defaultHost).toBe("terminal");
    expect(decodeInstantLaunchSettings(null).defaultHost).toBe("terminal");
  });
});
