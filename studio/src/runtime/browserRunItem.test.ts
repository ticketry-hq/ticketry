import { afterEach, describe, expect, it, vi } from "vitest";

import { ApiError } from "../shared/api/errors";
import { browserRunItem } from "./browserRunItem";

function json(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

describe("browser Run item through the adapter", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("reads the adapter's chat host once, and asks again after a failed read", async () => {
    const fetchMock = vi.fn()
      .mockRejectedValueOnce(new TypeError("adapter down"))
      .mockResolvedValueOnce(json(200, { edition: "pocock", chatHost: true }));
    vi.stubGlobal("fetch", fetchMock);
    vi.spyOn(console, "warn").mockImplementation(() => {});
    const runItem = browserRunItem("http://127.0.0.1:8790/graphql");

    expect(await runItem.chatHostInstalled()).toBe(false);
    expect(await runItem.chatHostInstalled()).toBe(true);
    expect(await runItem.chatHostInstalled()).toBe(true);

    expect(fetchMock).toHaveBeenCalledTimes(2);
    expect(fetchMock).toHaveBeenCalledWith(
      "http://127.0.0.1:8790/runtime-configuration",
      { cache: "no-store" },
    );
  });

  it("posts the item and a chosen host, and throws a refusal's code as a launch does", async () => {
    const fetchMock = vi.fn()
      .mockResolvedValueOnce(json(200, { agent_run_id: "run-1" }))
      .mockResolvedValueOnce(json(422, { code: "chat_folder_not_a_checkout" }))
      .mockResolvedValueOnce(json(200, { agent_run_id: "run-chat", delivery: "already_sent" }));
    vi.stubGlobal("fetch", fetchMock);
    const runItem = browserRunItem("/graphql");

    await expect(runItem.launch("task-1")).resolves.toEqual({ agent_run_id: "run-1" });
    const refused = await runItem.launch("task-1", "t3_thread").catch((error: unknown) => error);

    expect(fetchMock).toHaveBeenNthCalledWith(1, "/run-item", expect.objectContaining({
      method: "POST",
      body: JSON.stringify({ issueId: "task-1" }),
    }));
    expect(fetchMock).toHaveBeenNthCalledWith(2, "/run-item", expect.objectContaining({
      body: JSON.stringify({ issueId: "task-1", host: "t3_thread" }),
    }));
    // The shape a refused GraphQL launch throws: the refusal copy reads `body.code`.
    expect(refused).toBeInstanceOf(ApiError);
    expect((refused as ApiError).body).toMatchObject({ code: "chat_folder_not_a_checkout" });
    // CDN-3634: what the press did in the ticket's running chat passes through.
    await expect(runItem.launch("task-1")).resolves.toEqual({
      agent_run_id: "run-chat",
      delivery: "already_sent",
    });
  });
});
