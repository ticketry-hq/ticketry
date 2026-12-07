import { describe, expect, it } from "vitest";
import {
  workspaceTabOrderForPersistence,
  workspaceTabOrderFromJson,
} from "./types";

describe("workspace tab identities", () => {
  it("strips chat and changes before saving", () => {
    expect(
      workspaceTabOrderForPersistence([
        { kind: "details" },
        { kind: "changes" },
        { kind: "terminal", id: "run-1" },
        { kind: "chat", id: "run-1" },
      ]),
    ).toEqual([{ kind: "details" }, { kind: "terminal", id: "run-1" }]);
  });

  it("drops a leaked chat entry on read without wiping the saved order", () => {
    expect(
      workspaceTabOrderFromJson([
        { kind: "terminal", id: "run-1" },
        { kind: "chat", id: "run-1" },
        { kind: "details" },
      ]),
    ).toEqual({
      order: [{ kind: "terminal", id: "run-1" }, { kind: "details" }],
    });
  });

  it("still rejects an unknown kind", () => {
    expect(workspaceTabOrderFromJson([{ kind: "mystery", id: "x" }])).toEqual({
      order: [],
    });
  });
});
