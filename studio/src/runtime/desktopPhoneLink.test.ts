import { describe, expect, it, vi } from "vitest";
import { desktopPhoneLink } from "./desktopPhoneLink";
import type { DesktopInvoke } from "./desktopRuntime";

const STATUS = {
  enabled: true,
  listening: true,
  address: "http://127.0.0.1:45210",
  problem: null,
  devices: [
    { id: "d-1", name: "Test phone", pairedAt: "2026-12-23T09:00:00Z", lastSeenAt: null },
  ],
};

function answering(answers: Record<string, unknown>) {
  return vi.fn(async (command: string) => answers[command]);
}

function runtime(invoke: unknown) {
  return desktopPhoneLink(invoke as DesktopInvoke);
}

describe("desktop phone link", () => {
  it("sends each command with its arguments and reads the answers", async () => {
    const code = { code: "ABCD-2345", address: STATUS.address, expiresAt: "2026-12-23T09:05:00Z" };
    const invoke = answering({
      phone_link_status: STATUS,
      phone_link_set_enabled: { ...STATUS, enabled: false, listening: false },
      phone_link_create_code: code,
      phone_link_remove_device: { ...STATUS, devices: [] },
    });
    const link = runtime(invoke);

    await expect(link.status()).resolves.toEqual(STATUS);
    await expect(link.setEnabled(false)).resolves.toMatchObject({ enabled: false, listening: false });
    await expect(link.createCode()).resolves.toEqual(code);
    await expect(link.removeDevice("d-1")).resolves.toMatchObject({ devices: [] });
    expect(invoke.mock.calls).toEqual([
      ["phone_link_status", undefined],
      ["phone_link_set_enabled", { enabled: false }],
      ["phone_link_create_code", undefined],
      ["phone_link_remove_device", { deviceId: "d-1" }],
    ]);
  });

  it("keeps the sentence of a refusal, whether the desktop sends text or a code with a message", async () => {
    await expect(runtime(vi.fn(async () => { throw "The port is in use."; })).createCode())
      .rejects.toThrow("The port is in use.");
    await expect(runtime(vi.fn(async () => { throw { code: "off", message: "Turn the phone app on first." }; })).createCode())
      .rejects.toThrow("Turn the phone app on first.");
    await expect(runtime(vi.fn(async () => { throw null; })).status()).rejects.toThrow("Ticketry refused this.");
  });

  it("refuses a malformed answer rather than showing part of it", async () => {
    for (const answer of [null, { ...STATUS, devices: null }, { ...STATUS, address: "" }, { ...STATUS, devices: [{ id: "d-1" }] }]) {
      await expect(runtime(answering({ phone_link_status: answer })).status()).rejects.toThrow("could not read");
    }
    await expect(runtime(answering({ phone_link_create_code: { code: "ABCD-2345" } })).createCode())
      .rejects.toThrow("could not read");
  });
});
