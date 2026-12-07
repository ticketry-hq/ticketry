import { describe, expect, it } from "vitest";
import {
  resolveActiveWorkspaceTab,
  withChatTabs,
  type ActiveWorkspaceTabInputs,
} from "./resolveActiveWorkspaceTab";

const base: ActiveWorkspaceTabInputs = {
  storedActive: "details",
  terminalOnly: false,
  hasTerminals: true,
  activeTerminalId: "session-1",
  activeTerminalRunId: "run-1",
  chatRunIds: new Set(["run-1"]),
  activeDocumentId: null,
  hasChangesTab: false,
};

describe("resolveActiveWorkspaceTab", () => {
  it("shows a selected chat tab, even in a Conversation's terminal-only view", () => {
    for (const terminalOnly of [false, true]) {
      expect(resolveActiveWorkspaceTab({ ...base, storedActive: "chat", terminalOnly })).toEqual({
        activeKind: "chat",
        activeTab: { kind: "chat", id: "run-1" },
      });
    }
  });

  it("falls back from a chat tab that is not offered to its run's terminal", () => {
    expect(resolveActiveWorkspaceTab({
      ...base, storedActive: "chat", chatRunIds: new Set(),
    })).toEqual({ activeKind: "terminal", activeTab: { kind: "terminal", id: "session-1" } });
    expect(resolveActiveWorkspaceTab({
      ...base, storedActive: "chat", activeTerminalRunId: null,
    }).activeKind).toBe("terminal");
  });

  it("falls back to Details when neither the chat nor its terminal is there", () => {
    expect(resolveActiveWorkspaceTab({
      ...base, storedActive: "chat", hasTerminals: false, activeTerminalId: null,
    })).toEqual({ activeKind: "details", activeTab: { kind: "details" } });
  });

  it("keeps the existing terminal-only and fallback rules", () => {
    expect(resolveActiveWorkspaceTab({ ...base, terminalOnly: true }).activeKind).toBe("terminal");
    expect(resolveActiveWorkspaceTab({ ...base, storedActive: "doc" }).activeKind).toBe("details");
    expect(resolveActiveWorkspaceTab({
      ...base, storedActive: "doc", activeDocumentId: "doc-1",
    }).activeTab).toEqual({ kind: "doc", id: "doc-1" });
    expect(resolveActiveWorkspaceTab({ ...base, storedActive: "changes" }).activeKind).toBe("details");
    expect(resolveActiveWorkspaceTab({
      ...base, storedActive: "changes", hasChangesTab: true,
    }).activeTab).toEqual({ kind: "changes" });
    expect(resolveActiveWorkspaceTab({
      ...base, storedActive: "terminal", activeTerminalId: null,
    }).activeKind).toBe("details");
  });
});

describe("withChatTabs", () => {
  it("puts each chat tab right after its run's terminal tab", () => {
    const runs: Record<string, string> = { "session-1": "run-1", "session-2": "run-2" };
    expect(withChatTabs(
      [
        { kind: "details" },
        { kind: "terminal", id: "session-1" },
        { kind: "doc", id: "doc-1" },
        { kind: "terminal", id: "session-2" },
      ],
      (sessionId) => runs[sessionId] ?? null,
      new Set(["run-2", "run-1"]),
    )).toEqual([
      { kind: "details" },
      { kind: "terminal", id: "session-1" },
      { kind: "chat", id: "run-1" },
      { kind: "doc", id: "doc-1" },
      { kind: "terminal", id: "session-2" },
      { kind: "chat", id: "run-2" },
    ]);
  });

  it("adds nothing for a run without a chat tab", () => {
    const tabs = [{ kind: "terminal" as const, id: "session-1" }];
    expect(withChatTabs(tabs, () => "run-1", new Set())).toEqual(tabs);
    expect(withChatTabs(tabs, () => null, new Set(["run-1"]))).toEqual(tabs);
  });
});
