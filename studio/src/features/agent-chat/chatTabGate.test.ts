import { describe, expect, it } from "vitest";
import { chatTabGateOpen } from "./chatTabGate";

describe("chat tab gate", () => {
  it("opens in a development build only with ?agent-chat=1", () => {
    expect(chatTabGateOpen({ production: false, buildFlag: undefined, search: "?agent-chat=1" })).toBe(true);
    expect(chatTabGateOpen({ production: false, buildFlag: undefined, search: "" })).toBe(false);
    expect(chatTabGateOpen({ production: false, buildFlag: undefined, search: "?agent-chat=0" })).toBe(false);
    expect(chatTabGateOpen({ production: false, buildFlag: undefined, search: "?agent-chat=true" })).toBe(false);
  });

  it("stays closed in a production build unless it was built with the switch", () => {
    expect(chatTabGateOpen({ production: true, buildFlag: undefined, search: "?agent-chat=1" })).toBe(false);
    expect(chatTabGateOpen({ production: true, buildFlag: "0", search: "?agent-chat=1" })).toBe(false);
    expect(chatTabGateOpen({ production: true, buildFlag: "1", search: "?agent-chat=1" })).toBe(true);
    expect(chatTabGateOpen({ production: true, buildFlag: "1", search: "" })).toBe(false);
  });
});
