import { afterEach, describe, expect, it } from "vitest";
import {
  durableWorkspaceTarget,
  readStudioWorkspaceTarget,
  rememberStudioWorkspaceTarget,
} from "./studioWorkspaceTarget";

const KEY = "studio.activeWorkspaceByBucket:v1";

describe("studio workspace target", () => {
  afterEach(() => localStorage.clear());

  it("maps changes to details and chat to the run's terminal", () => {
    expect(durableWorkspaceTarget({ kind: "changes" })).toEqual({ kind: "details" });
    expect(durableWorkspaceTarget({ kind: "chat", agentRunId: "run-1" })).toEqual({
      kind: "terminal",
      agentRunId: "run-1",
    });
    expect(durableWorkspaceTarget({ kind: "doc", relPath: "a.md" })).toEqual({
      kind: "doc",
      relPath: "a.md",
    });
  });

  it("never saves a chat target, so a reload lands on the terminal tab", () => {
    rememberStudioWorkspaceTarget("bucket", { kind: "chat", agentRunId: "run-1" });
    expect(JSON.parse(localStorage.getItem(KEY) ?? "{}")).toEqual({
      bucket: { kind: "terminal", agentRunId: "run-1" },
    });
    expect(readStudioWorkspaceTarget("bucket")).toEqual({
      kind: "terminal",
      agentRunId: "run-1",
    });
  });

  it("reads a leaked chat entry as the run's terminal", () => {
    localStorage.setItem(
      KEY,
      JSON.stringify({ bucket: { kind: "chat", agentRunId: "run-2" } }),
    );
    expect(readStudioWorkspaceTarget("bucket")).toEqual({
      kind: "terminal",
      agentRunId: "run-2",
    });
  });
});
