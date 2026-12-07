import { act, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { useModalStore } from "../app/modal/modalStore";
import { ChatTabBody } from "../features/agent-chat";
import type { AgentChatStateEvent, ChatHostStatus } from "../runtime";

const fake = vi.hoisted(() => {
  let listener: ((event: AgentChatStateEvent) => void) | null = null;
  const views = {
    select: vi.fn(async (_runId: string, _selection: number) => {}),
    place: vi.fn(async () => {}),
    deselect: vi.fn(async () => {}),
    setOverlay: vi.fn(async (_open: boolean) => {}),
    focus: vi.fn(async () => {}),
    close: vi.fn(async () => {}),
    subscribeState: vi.fn(async (next: (event: AgentChatStateEvent) => void) => {
      listener = next;
      return () => {};
    }),
  };
  return { views, emit: (event: AgentChatStateEvent) => listener?.(event) };
});

vi.mock("../runtime", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../runtime")>()),
  studioRuntime: () => ({
    agentChat: {
      endpoint: async () => ({
        origin: "http://127.0.0.1:3773",
        environmentId: "env-1",
        threads: { "run-1": "thread-1" },
      }),
      views: fake.views,
      subscribeHostStatus: async (listener: (status: ChatHostStatus) => void) => {
        listener({ state: "ready", reason: null, found: null, expected: null });
        return () => {};
      },
      restartHost: async () => true,
    },
  }),
}));

describe("overhaul acceptance — agent chat occlusion", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    window.history.replaceState({}, "", "/?agent-chat=1");
    useModalStore.setState({ modalStack: [] });
  });

  afterEach(() => {
    useModalStore.setState({ modalStack: [] });
  });

  it("[overhaul-922] hides a live chat under a Ticketry modal and shows it again when the modal closes", async () => {
    const view = render(<ChatTabBody runId="run-1" selected />);
    await act(async () => {});
    const selection = fake.views.select.mock.calls[0]?.[1] ?? 0;
    act(() => fake.emit({ runId: "run-1", selection, state: "live" }));
    expect(screen.queryByTestId("agent-chat-skeleton")).toBeNull();
    expect(fake.views.setOverlay).not.toHaveBeenCalled();

    // Overlay updates are sent one at a time, after the one before resolved.
    await act(async () => useModalStore.getState().openSettings());
    expect(fake.views.setOverlay.mock.calls).toEqual([[true]]);
    // The body shows the Covered skeleton while the native page is hidden.
    expect(screen.getByTestId("agent-chat-skeleton")).toBeInTheDocument();

    await act(async () => useModalStore.setState({ modalStack: [] }));
    expect(fake.views.setOverlay.mock.calls).toEqual([[true], [false]]);
    expect(screen.queryByTestId("agent-chat-skeleton")).toBeNull();

    // Leaving the chat while a modal is open still releases the overlay so the
    // next selection is not held hidden.
    act(() => useModalStore.getState().openSettings());
    view.unmount();
    await act(async () => {});
    expect(fake.views.setOverlay.mock.calls).toEqual([[true], [false], [true], [false]]);
    expect(fake.views.deselect).toHaveBeenCalledWith("run-1", selection);
  });
});
