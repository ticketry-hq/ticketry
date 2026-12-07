import { describe, expect, it } from "vitest";
import { chatAvailableFor, chatTabGateOpen } from "./chatTabGate";

describe("chat gates", () => {
  it("offers chat in a development build, or a production build made with the switch", () => {
    expect(chatAvailableFor({ production: false, buildFlag: undefined })).toBe(true);
    expect(chatAvailableFor({ production: false, buildFlag: "1" })).toBe(true);
    expect(chatAvailableFor({ production: true, buildFlag: undefined })).toBe(false);
    expect(chatAvailableFor({ production: true, buildFlag: "1" })).toBe(true);
  });

  it("opens the development thread map in a development build only with ?agent-chat=1", () => {
    expect(chatTabGateOpen({ production: false, buildFlag: undefined, search: "?agent-chat=1" })).toBe(true);
    expect(chatTabGateOpen({ production: false, buildFlag: undefined, search: "" })).toBe(false);
    expect(chatTabGateOpen({ production: false, buildFlag: undefined, search: "?agent-chat=0" })).toBe(false);
    expect(chatTabGateOpen({ production: false, buildFlag: undefined, search: "?agent-chat=true" })).toBe(false);
  });

  it("keeps the thread map closed in a production build unless it was built with the switch", () => {
    expect(chatTabGateOpen({ production: true, buildFlag: undefined, search: "?agent-chat=1" })).toBe(false);
    expect(chatTabGateOpen({ production: true, buildFlag: "0", search: "?agent-chat=1" })).toBe(false);
    expect(chatTabGateOpen({ production: true, buildFlag: "1", search: "?agent-chat=1" })).toBe(true);
    expect(chatTabGateOpen({ production: true, buildFlag: "1", search: "" })).toBe(false);
  });
});
