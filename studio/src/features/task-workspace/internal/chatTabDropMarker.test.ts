import { describe, expect, it } from "vitest";
import { chatTabDropMarker, terminalTabDropMarker } from "./chatTabDropMarker";

describe("drop markers beside a chat tab", () => {
  it("draws a terminal's far marker on its chat tab, where the dropped tab lands", () => {
    expect(terminalTabDropMarker("far", true)).toBeNull();
    expect(chatTabDropMarker("far")).toBe("far");
  });

  it("keeps the near marker on the terminal", () => {
    expect(terminalTabDropMarker("near", true)).toBe("near");
    expect(chatTabDropMarker("near")).toBeNull();
  });

  it("leaves a terminal without a chat tab unchanged", () => {
    expect(terminalTabDropMarker("far", false)).toBe("far");
    expect(terminalTabDropMarker(null, false)).toBeNull();
    expect(chatTabDropMarker(null)).toBeNull();
  });
});
