import { describe, expect, it } from "vitest";
import {
  workspaceTabOrderForPersistence,
  workspaceTabOrderFromJson,
} from "./types";

describe("workspace tab identities", () => {
  it("strips only the retired Changes tab before saving", () => {
    expect(
      workspaceTabOrderForPersistence([
        { kind: "details" },
        { kind: "changes" },
        { kind: "terminal", id: "run-1" },
        { kind: "chat", id: "run-1" },
      ]),
    ).toEqual([
      { kind: "details" },
      { kind: "terminal", id: "run-1" },
      { kind: "chat", id: "run-1" },
    ]);
  });

  it("reads a saved chat entry, which the server keeps only for the item's own chat runs", () => {
    expect(
      workspaceTabOrderFromJson([
        { kind: "terminal", id: "run-1" },
        { kind: "chat", id: "run-1" },
        { kind: "changes" },
        { kind: "details" },
      ]),
    ).toEqual({
      order: [
        { kind: "terminal", id: "run-1" },
        { kind: "chat", id: "run-1" },
        { kind: "details" },
      ],
    });
  });

  it("still rejects an unknown kind or a chat entry with no run", () => {
    expect(workspaceTabOrderFromJson([{ kind: "mystery", id: "x" }])).toEqual({
      order: [],
    });
    expect(workspaceTabOrderFromJson([{ kind: "chat" }])).toEqual({ order: [] });
  });
});
