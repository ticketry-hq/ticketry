import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { createBrowserPhoneLink } from "./browserPhoneLink";
import { phoneLinkFailure } from "./phoneLinkFailure";

const request = vi.fn<typeof fetch>();
const json = (status: number, body: unknown) => new Response(JSON.stringify(body), { status });
const pairing = { address: "http://127.0.0.1:45210", code: "ABCD-EFGH", deviceName: "Browser" };

async function paired() {
  const link = createBrowserPhoneLink();
  request.mockResolvedValueOnce(json(200, { token: "t0ken", macId: "mac-1", macName: "Sample Mac" }));
  await link.pair(pairing);
  request.mockReset();
  return link;
}

beforeEach(() => void vi.stubGlobal("fetch", request));
afterEach(() => {
  vi.unstubAllGlobals();
  request.mockReset();
});

describe("the phone link in a browser", () => {
  it("pairs, remembers the Mac without showing the sign-in, and forgets it", async () => {
    const link = await paired();
    const mac = { address: pairing.address, macId: "mac-1", macName: "Sample Mac" };
    expect(await createBrowserPhoneLink().paired()).toEqual(mac);
    await link.forget();
    expect(await link.paired()).toBeNull();
    await expect(link.get("/runs/r/conversation")).rejects.toMatchObject({ code: "removed" });
    expect(request).not.toHaveBeenCalled();
  });

  it("signs every call and names its protocol", async () => {
    const link = await paired();
    request.mockResolvedValueOnce(json(200, { delivery: "sent" }));
    expect(await link.post("/runs/r/reply", { text: "Yes" })).toEqual({ delivery: "sent" });
    const [path, init] = request.mock.calls[0]!;
    expect(path).toBe("/phone-link/runs/r/reply");
    expect(init).toMatchObject({
      method: "POST",
      body: "{\"text\":\"Yes\"}",
      headers: { authorization: "Bearer t0ken", "x-ticketry-phone-protocol": "3" },
    });
  });

  it("names a document without the sign-in, by the key its calls carry", async () => {
    const link = await paired();
    request.mockResolvedValueOnce(json(200, {}));
    await link.get("/runs/r/conversation");
    const { headers } = request.mock.calls[0]![1] as { headers: Record<string, string> };
    const url = link.documentUrl("doc 1", "a picture/dot.svg");
    expect(url).toBe(`/phone-files/${headers["x-ticketry-phone-file-key"]}/doc%201/a%20picture/dot.svg`);
    expect(url).not.toContain("t0ken");
  });

  it.each([
    [401, "removed"], [403, "code_refused"], [426, "needs_update"],
    [502, "unreachable"], [409, "refused"], [422, "refused"], [503, "refused"],
  ])("reads %i as %s", async (status, code) => {
    const link = await paired();
    request.mockResolvedValueOnce(json(status, { code: "stable_code", message: "Plain words." }));
    await expect(link.get("/runs/r/conversation"))
      .rejects.toMatchObject({ code, reason: "stable_code", message: "Plain words." });
  });

  it("calls a Mac that does not answer unreachable", async () => {
    const link = await paired();
    request.mockRejectedValueOnce(new TypeError("Failed to fetch"));
    await expect(link.graphQl.graphql_execute("{}")).rejects.toMatchObject({ code: "unreachable" });
  });
});

describe("its live stream", () => {
  async function subscribed() {
    const link = await paired();
    let stream!: ReadableStreamDefaultController<Uint8Array>;
    request.mockResolvedValueOnce(new Response(new ReadableStream({ start(it) { stream = it; } })));
    const onEvent = vi.fn();
    await link.graphQl.graphql_subscribe("s1", "{\"query\":\"q\"}", onEvent);
    return { link, stream, onEvent };
  }
  const bytes = (text: string) => new TextEncoder().encode(text);

  it("passes on whole frames, skips keep-alives, and says when it ended", async () => {
    const { stream, onEvent } = await subscribed();
    expect(JSON.parse(request.mock.calls[0]![1]!.body as string))
      .toEqual({ subscriptionId: "s1", request: "{\"query\":\"q\"}" });
    stream.enqueue(bytes("data: {\"a\""));
    stream.enqueue(bytes(":1}\n\n: keep-alive\n\ndata: {\"b\":2}\n\n"));
    await vi.waitFor(() => expect(onEvent.mock.calls).toEqual([["{\"a\":1}"], ["{\"b\":2}"]]));
    stream.error(new TypeError("network lost"));
    await vi.waitFor(() => expect(onEvent).toHaveBeenLastCalledWith("{\"type\":\"complete\"}"));
  });

  it("says nothing more once the page let go of it", async () => {
    const { link, onEvent } = await subscribed();
    expect(await link.graphQl.graphql_unsubscribe("s1")).toBe(true);
    expect(request.mock.calls[0]![1]!.signal!.aborted).toBe(true);
    await new Promise((resolve) => setTimeout(resolve));
    expect(onEvent).not.toHaveBeenCalled();
  });
});

describe("telling a link failure from another", () => {
  it("finds it as an Error, as the app's plain object, and inside another error", () => {
    const plain = { code: "refused", message: "No.", reason: "ticket_closed" };
    expect(phoneLinkFailure(plain)).toMatchObject(plain);
    expect(phoneLinkFailure(Object.assign(new Error("wrapped"), { cause: plain }))).toMatchObject(plain);
    expect(phoneLinkFailure(Object.assign(new Error("other"), { code: "not_found" }))).toBeNull();
    expect(phoneLinkFailure("text")).toBeNull();
  });
});
