import { afterEach, describe, expect, it } from "vitest";
import {
  durableWorkspaceTarget,
  readStudioWorkspaceTarget,
  rememberStudioWorkspaceTarget,
} from "./studioWorkspaceTarget";

const KEY = "studio.activeWorkspaceByBucket:v2";
const V1_KEY = "studio.activeWorkspaceByBucket:v1";

describe("studio workspace target", () => {
  afterEach(() => localStorage.clear());

  it("maps changes to details and keeps every other target as itself", () => {
    expect(durableWorkspaceTarget({ kind: "changes" })).toEqual({ kind: "details" });
    expect(durableWorkspaceTarget({ kind: "chat", agentRunId: "run-1" })).toEqual({
      kind: "chat",
      agentRunId: "run-1",
    });
    expect(durableWorkspaceTarget({ kind: "doc", relPath: "a.md" })).toEqual({
      kind: "doc",
      relPath: "a.md",
    });
  });

  it("saves a chat target, so a reload lands on the chat tab", () => {
    rememberStudioWorkspaceTarget("bucket", { kind: "chat", agentRunId: "run-1" });
    expect(JSON.parse(localStorage.getItem(KEY) ?? "{}")).toEqual({
      bucket: { kind: "chat", agentRunId: "run-1" },
    });
    expect(readStudioWorkspaceTarget("bucket")).toEqual({
      kind: "chat",
      agentRunId: "run-1",
    });
  });

  it("round-trips a reopened chat's preserved mark and drops the flag on explicit selection", () => {
    const reopened = { kind: "chat", agentRunId: "run-1", preserveOutsideActivity: true } as const;
    rememberStudioWorkspaceTarget("bucket", reopened);
    expect(readStudioWorkspaceTarget("bucket")).toEqual(reopened);
    rememberStudioWorkspaceTarget("bucket", { kind: "chat", agentRunId: reopened.agentRunId });
    expect(readStudioWorkspaceTarget("bucket")).toEqual({ kind: "chat", agentRunId: reopened.agentRunId });
  });

  it("reads the v1 key once and moves it to v2", () => {
    localStorage.setItem(
      V1_KEY,
      JSON.stringify({ bucket: { kind: "terminal", agentRunId: "run-2" } }),
    );
    expect(readStudioWorkspaceTarget("bucket")).toEqual({
      kind: "terminal",
      agentRunId: "run-2",
    });
    expect(localStorage.getItem(V1_KEY)).toBeNull();
    expect(JSON.parse(localStorage.getItem(KEY) ?? "{}")).toEqual({
      bucket: { kind: "terminal", agentRunId: "run-2" },
    });
  });
});
