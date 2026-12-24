import { describe, expect, it, vi } from "vitest";

import { PhoneLinkError } from "./phoneLink";
import { createTauriPhoneLink, type PhoneInvoke } from "./tauriPhoneLink";

function linkOver(answer: (command: string, args?: Record<string, unknown>) => unknown) {
  const invoke = vi.fn(async (command: string, args?: Record<string, unknown>) => answer(command, args));
  const link = createTauriPhoneLink(invoke as PhoneInvoke, (onFrame) => ({ channel: onFrame }));
  return { invoke, link };
}

describe("the phone link inside the app", () => {
  it("names the Rust commands and their arguments exactly", async () => {
    const mac = { address: "http://127.0.0.1:45210", macId: "mac-1", macName: "Desk Mac" };
    const { invoke, link } = linkOver((command) => (command === "phone_pair" ? mac : null));
    const pairing = { address: mac.address, code: "ABCD-EFGH", deviceName: "My phone" };

    await expect(link.paired()).resolves.toBeNull();
    await expect(link.pair(pairing)).resolves.toEqual(mac);
    await link.graphQl.graphql_execute('{"query":"q"}');
    await link.graphQl.graphql_unsubscribe("runs-1");
    await link.get("/runs/run-1/conversation?after=2");
    await link.post("/runs/run-1/reply", { requestId: "r-1", text: "Yes" });
    await link.forget();

    expect(invoke.mock.calls).toEqual([
      ["phone_paired", undefined],
      ["phone_pair", pairing],
      ["phone_graphql_execute", { request: '{"query":"q"}' }],
      ["phone_graphql_unsubscribe", { subscriptionId: "runs-1" }],
      ["phone_call", { method: "GET", path: "/runs/run-1/conversation?after=2" }],
      ["phone_call", {
        method: "POST",
        path: "/runs/run-1/reply",
        body: { requestId: "r-1", text: "Yes" },
      }],
      ["phone_forget", undefined],
    ]);
  });

  it("hands subscription frames from the channel to the subscriber", async () => {
    let sendFrame: ((frame: string) => void) | undefined;
    const { invoke, link } = linkOver((_command, args) => {
      sendFrame = (args?.onFrame as { channel: (frame: string) => void }).channel;
      return '{"type":"accepted"}';
    });
    const frames: string[] = [];
    await expect(
      link.graphQl.graphql_subscribe("runs-1", '{"query":"s"}', (frame) => frames.push(frame)),
    ).resolves.toBe('{"type":"accepted"}');
    expect(invoke.mock.calls[0]).toEqual([
      "phone_graphql_subscribe",
      { subscriptionId: "runs-1", request: '{"query":"s"}', onFrame: expect.anything() },
    ]);
    sendFrame?.('{"type":"next"}');
    sendFrame?.('{"type":"complete"}');
    expect(frames).toEqual(['{"type":"next"}', '{"type":"complete"}']);
  });

  it("turns every rejection into a phone link error", async () => {
    let rejection: unknown = {
      code: "refused",
      message: "The chat is not running.",
      reason: "chat_host_unavailable",
    };
    const { link } = linkOver(() => {
      throw rejection;
    });
    const failure = () => link.get("/runs/run-1/conversation").catch((error: unknown) => error);

    const refused = await failure();
    expect(refused).toBeInstanceOf(PhoneLinkError);
    expect(refused).toMatchObject({
      code: "refused",
      message: "The chat is not running.",
      reason: "chat_host_unavailable",
    });

    rejection = { code: "unreachable", message: "Your Mac did not answer.", reason: null };
    expect(await failure()).toMatchObject({ code: "unreachable", reason: null });

    // Tauri's own refusal, for example a command the window may not call.
    rejection = "phone_call not allowed";
    expect(await failure()).toMatchObject({ code: "refused", message: "phone_call not allowed" });
  });
});
