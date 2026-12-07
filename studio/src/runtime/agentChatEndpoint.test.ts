import { afterEach, describe, expect, it, vi } from "vitest";
import {
  parseAgentChatEndpoint,
  parseAgentChatStateEvent,
} from "./agentChatEndpoint";
import { browserAgentChat } from "./browserAgentChat";
import { desktopAgentChat } from "./desktopAgentChat";

const endpoint = {
  origin: "http://127.0.0.1:3773",
  environmentId: "env-1",
  threads: { "run-1": "thread-1" },
};

describe("agent chat runtime", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("accepts the public endpoint view and rejects malformed ones", () => {
    expect(parseAgentChatEndpoint(endpoint)).toEqual(endpoint);
    expect(parseAgentChatEndpoint(null)).toBeNull();
    expect(() => parseAgentChatEndpoint({ ...endpoint, origin: "file:///x" })).toThrow();
    expect(() => parseAgentChatEndpoint({ ...endpoint, origin: "http://h/x" })).toThrow();
    expect(() => parseAgentChatEndpoint({ ...endpoint, environmentId: "" })).toThrow();
    expect(() => parseAgentChatEndpoint({ ...endpoint, threads: { a: 1 } })).toThrow();
  });

  it("drops state events with unknown states or selections", () => {
    expect(
      parseAgentChatStateEvent({ runId: "r", selection: 2, state: "live" }),
    ).toEqual({ runId: "r", selection: 2, state: "live" });
    expect(parseAgentChatStateEvent({ runId: "r", selection: 2, state: "gone" })).toBeNull();
    expect(parseAgentChatStateEvent({ runId: "r", selection: "2", state: "live" })).toBeNull();
  });

  it("desktop calls the agent_chat commands with camelCase arguments", async () => {
    const invoke = vi.fn(async (command: string) =>
      command === "agent_chat_endpoint" ? endpoint : undefined,
    );
    let handler: ((event: { payload: unknown }) => void) | null = null;
    const listen = vi.fn(async (_event: string, next: typeof handler) => {
      handler = next;
      return () => {};
    });
    const chat = desktopAgentChat(invoke as never, listen as never);
    expect(await chat.endpoint()).toEqual(endpoint);
    const frame = { x: 1, y: 2, width: 3, height: 4, viewportWidth: 5, viewportHeight: 6 };
    await chat.views!.select("run-1", 7);
    await chat.views!.place("run-1", frame);
    await chat.views!.deselect("run-1", 7);
    await chat.views!.setOverlay(true);
    await chat.views!.focus("run-1");
    await chat.views!.close("run-1");
    expect(invoke.mock.calls.slice(1)).toEqual([
      ["agent_chat_select", { runId: "run-1", selection: 7 }],
      ["agent_chat_place", { runId: "run-1", frame }],
      ["agent_chat_deselect", { runId: "run-1", selection: 7 }],
      ["agent_chat_set_overlay", { open: true }],
      ["agent_chat_focus", { runId: "run-1" }],
      ["agent_chat_close", { runId: "run-1" }],
    ]);
    const states: unknown[] = [];
    await chat.views!.subscribeState((event) => states.push(event));
    expect(listen).toHaveBeenCalledWith("agent-chat-state", expect.any(Function));
    handler!({ payload: { runId: "run-1", selection: 7, state: "live" } });
    handler!({ payload: { runId: "run-1", selection: 7, state: "nonsense" } });
    expect(states).toEqual([{ runId: "run-1", selection: 7, state: "live" }]);
  });

  it("browser reads /agent-chat-dev beside the GraphQL endpoint and has no views", async () => {
    const fetchMock = vi.fn(async () => new Response(JSON.stringify(endpoint)));
    vi.stubGlobal("fetch", fetchMock);
    const chat = browserAgentChat("/graphql");
    expect(chat.views).toBeUndefined();
    expect(await chat.endpoint()).toEqual(endpoint);
    expect(fetchMock).toHaveBeenCalledWith("/agent-chat-dev", { cache: "no-store" });

    fetchMock.mockResolvedValueOnce(new Response("missing", { status: 404 }));
    expect(await browserAgentChat("http://127.0.0.1:8790/graphql").endpoint()).toBeNull();
    expect(fetchMock).toHaveBeenLastCalledWith(
      "http://127.0.0.1:8790/agent-chat-dev",
      { cache: "no-store" },
    );
  });
});
