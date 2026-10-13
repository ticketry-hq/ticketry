import { describe, expect, it, vi } from "vitest";

import {
  createDesktopRuntime,
  type DesktopInvoke,
} from "./desktopRuntime";

describe("desktop runtime diagnostics", () => {
  it("returns each provider installation outcome and allows an explicit retry", async () => {
    const first = {
      providers: [
        { provider: "claude", outcome: "failed", reason: "locked" },
        { provider: "codex", outcome: "registered", reason: null },
      ],
    };
    const retried = {
      providers: [
        { provider: "claude", outcome: "registered", reason: null },
        { provider: "codex", outcome: "unchanged", reason: null },
      ],
    };
    const invoke = vi.fn()
      .mockResolvedValueOnce({
        serviceHealth: {
          state: "ready",
          service: null,
          message: null,
          logPointer: null,
        },
        initialNotices: [],
      })
      .mockResolvedValueOnce(first)
      .mockResolvedValueOnce(retried);
    const runtime = await createDesktopRuntime({ invoke });

    await expect(runtime.applyGlobalMcpSetup?.()).resolves.toEqual(first);
    await expect(runtime.applyGlobalMcpSetup?.()).resolves.toEqual(retried);
  });

  it("checks configured connections through the read-only desktop command and preserves mixed outcomes", async () => {
    const result = { providers: [
      { provider: "claude", outcome: "unchanged", reason: null,
        connection: { outcome: "connected", reason: null } },
      { provider: "codex", outcome: "unchanged", reason: null,
        connection: { outcome: "failed", reason: "connection_closed" } },
    ] };
    const invoke = vi.fn()
      .mockResolvedValueOnce({ serviceHealth: { state: "ready", service: null,
        message: null, logPointer: null }, initialNotices: [] })
      .mockResolvedValueOnce(result);
    const runtime = await createDesktopRuntime({ invoke });
    await expect(runtime.checkGlobalMcpConnections?.()).resolves.toEqual(result);
    expect(invoke).toHaveBeenLastCalledWith("desktop_check_global_mcp_connections");
  });

  it("publishes the Rust runtime instance to the renderer", async () => {
    const configuration = {
      runtimeInstance: "runtime-1",
      serviceHealth: {
        state: "ready",
        service: null,
        message: null,
        logPointer: null,
      },
      initialNotices: [],
    };
    const invoke: DesktopInvoke = async <T>() => configuration as T;

    const runtime = await createDesktopRuntime({ invoke });

    expect(runtime.startup().runtimeInstance).toBe("runtime-1");
  });

  it("reads the latest Crash Report collection outcome through one fixed command", async () => {
    const invoke = vi.fn()
      .mockResolvedValueOnce({
        serviceHealth: {
          state: "ready",
          service: null,
          message: null,
          logPointer: null,
        },
        initialNotices: [],
      })
      .mockResolvedValueOnce({ status: "report_collected" });
    const runtime = await createDesktopRuntime({ invoke });

    await expect(
      runtime.crashReports?.latestCollectionOutcome(),
    ).resolves.toEqual({ status: "report_collected" });
    expect(invoke).toHaveBeenLastCalledWith(
      "desktop_latest_crash_collection_outcome",
    );
  });

  it("reveals the fixed Crash Report folder through one command", async () => {
    const invoke = vi.fn().mockResolvedValue({
      serviceHealth: {
        state: "ready",
        service: null,
        message: null,
        logPointer: null,
      },
      initialNotices: [],
    });
    const runtime = await createDesktopRuntime({ invoke });

    await runtime.crashReports?.revealFolder();

    expect(invoke).toHaveBeenLastCalledWith(
      "desktop_reveal_crash_report_folder",
    );
  });
});
