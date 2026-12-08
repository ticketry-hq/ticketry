import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type {
  AgentChatEndpoint,
  AgentChatStateEvent,
  AgentChatViewState,
  ChatHostStatus,
} from "../../runtime";
import { CHAT_HOST_CHECK_TIMEOUT_MS, resetChatHostStatusForTests } from "./chatHostStatus";
import { fakeInstallRuntime, installStatus } from "../../test/chatHostInstallFixture";
import { resetChatHostInstallForTests } from "./chatHostInstall";
import { ChatTabBody } from "./ChatTabBody";
import { resetChatEndpointForTests } from "./chatEndpoint";
import { resetChatOverlayForTests } from "./useChatOverlayOcclusion";
import { resetChatViewStateForTests } from "./useChatViewState";
import { resetOutsideActivityAcknowledgementsForTests } from "./useOutsideActivityAcknowledgement";

const fake = vi.hoisted(() => {
  let listener: ((event: AgentChatStateEvent) => void) | null = null;
  const views = {
    select: vi.fn(async (_runId: string, _selection: number) => {}),
    place: vi.fn(async () => {}),
    deselect: vi.fn(async () => {}),
    setOverlay: vi.fn(async () => {}),
    focus: vi.fn(async () => {}),
    close: vi.fn(async () => {}),
    subscribeState: vi.fn(async (next: (event: AgentChatStateEvent) => void) => {
      listener = next;
      return () => {};
    }),
  };
  const endpoint: AgentChatEndpoint = {
    origin: "http://127.0.0.1:3773",
    environmentId: "env-1",
    threads: { "run-1": "thread-1" },
  };
  let hostListener: ((status: ChatHostStatus) => void) | null = null;
  return {
    views,
    endpoint,
    desktop: true,
    emit: (event: AgentChatStateEvent) => listener?.(event),
    subscribeHostStatus: vi.fn(async (next: (status: ChatHostStatus) => void) => {
      hostListener = next;
      return () => {};
    }),
    restartHost: vi.fn(async () => true),
    host: (status: ChatHostStatus) => hostListener?.(status),
    acknowledge: vi.fn(async (_runId: string) => {}),
    install: undefined as unknown,
  };
});

vi.mock("../agents/terminal", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../agents/terminal")>()),
  acknowledgeChatOutsideActivity: fake.acknowledge,
}));

vi.mock("../../runtime", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../runtime")>()),
  studioRuntime: () => ({
    agentChat: {
      endpoint: async () => fake.endpoint,
      views: fake.desktop ? fake.views : undefined,
      subscribeHostStatus: fake.subscribeHostStatus,
      restartHost: fake.restartHost,
      install: fake.install,
    },
  }),
}));

function lastSelection(): number {
  return fake.views.select.mock.calls.at(-1)?.[1] ?? 0;
}

async function selectChat() {
  const view = render(<ChatTabBody runId="run-1" selected />);
  await act(async () => {});
  return view;
}

function emit(state: AgentChatViewState, selection = lastSelection()) {
  act(() => fake.emit({ runId: "run-1", selection, state }));
}

describe("ChatTabBody", () => {
  beforeEach(() => {
    fake.desktop = true;
    vi.clearAllMocks();
    window.history.replaceState({}, "", "/?agent-chat=1");
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue(
      { left: 0, top: 0, right: 400, bottom: 300, width: 400, height: 300, x: 0, y: 0 } as DOMRect,
    );
  });

  afterEach(() => {
    resetChatViewStateForTests();
    resetChatOverlayForTests();
    resetChatEndpointForTests();
    resetChatHostStatusForTests();
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("draws the skeleton at once and selects after listening for state", async () => {
    render(<ChatTabBody runId="run-1" selected />);
    expect(screen.getByTestId("agent-chat-skeleton")).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("Loading this chat");
    await act(async () => {});
    expect(fake.views.subscribeState.mock.invocationCallOrder[0])
      .toBeLessThan(fake.views.select.mock.invocationCallOrder[0]);
    expect(fake.views.select).toHaveBeenCalledWith("run-1", 1);
    expect(fake.views.place).toHaveBeenCalledWith("run-1", expect.objectContaining({
      width: expect.any(Number), viewportWidth: expect.any(Number),
    }));
  });

  it("draws nothing over a live chat and moves the keyboard into it once", async () => {
    await selectChat();
    emit("live");
    expect(screen.queryByTestId("agent-chat-skeleton")).toBeNull();
    expect(screen.queryByRole("status")).toBeNull();
    emit("live");
    expect(fake.views.focus).toHaveBeenCalledTimes(1);
    expect(fake.views.focus).toHaveBeenCalledWith("run-1");
  });

  it("ignores state from an older selection", async () => {
    const view = await selectChat();
    const first = lastSelection();
    view.rerender(<ChatTabBody runId="run-1" selected={false} />);
    view.rerender(<ChatTabBody runId="run-1" selected />);
    await act(async () => {});
    expect(lastSelection()).toBeGreaterThan(first);
    emit("live", first);
    expect(screen.getByTestId("agent-chat-skeleton")).toBeInTheDocument();
    expect(fake.views.deselect).toHaveBeenCalledWith("run-1", first);
  });

  it("adds the sign-in text only after a second", async () => {
    vi.useFakeTimers();
    render(<ChatTabBody runId="run-1" selected />);
    await act(async () => {});
    emit("signing-in");
    expect(screen.queryByText("Signing in to the chat host…")).toBeNull();
    act(() => vi.advanceTimersByTime(1000));
    expect(screen.getByRole("status")).toHaveTextContent("Signing in to the chat host…");
  });

  it("offers Retry when the host is unreachable: close, then a fresh select", async () => {
    await selectChat();
    const first = lastSelection();
    emit("host-unreachable");
    expect(screen.getByRole("status")).toHaveTextContent(
      "Chat host is not responding. The agent may still be running.",
    );
    expect(screen.getByTestId("agent-chat-icon-error")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    expect(screen.getByTestId("agent-chat-skeleton")).toBeInTheDocument();
    await act(async () => {});
    expect(fake.views.close).toHaveBeenCalledWith("run-1");
    expect(fake.views.close.mock.invocationCallOrder[0])
      .toBeLessThan(fake.views.select.mock.invocationCallOrder.at(-1)!);
    expect(lastSelection()).toBeGreaterThan(first);
  });

  it("brings a wandered chat back to its thread", async () => {
    await selectChat();
    emit("wandered");
    expect(screen.getByRole("status")).toHaveTextContent("This chat left its thread.");
    expect(screen.getByTestId("agent-chat-skeleton")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Back to this chat" }));
    await act(async () => {});
    expect(fake.views.close).toHaveBeenCalledWith("run-1");
    expect(fake.views.select).toHaveBeenCalledTimes(2);
  });

  it("names archived and missing threads without a retry", async () => {
    await selectChat();
    emit("thread-archived");
    expect(screen.getByRole("status")).toHaveTextContent("This chat was archived on the chat host.");
    expect(screen.queryByRole("button")).toBeNull();
    emit("thread-missing");
    expect(screen.getByRole("status")).toHaveTextContent("This chat no longer exists on the chat host.");
  });

  it("explains a refused select and offers Retry", async () => {
    fake.views.select.mockRejectedValueOnce("this run has no chat thread");
    await selectChat();
    expect(screen.getByRole("status")).toHaveTextContent(
      "Could not open this chat: this run has no chat thread",
    );
    expect(screen.getByRole("button", { name: "Retry" })).toBeInTheDocument();
  });

  it("deselects when the tab is no longer selected or goes away", async () => {
    const view = await selectChat();
    const selection = lastSelection();
    view.unmount();
    expect(fake.views.deselect).toHaveBeenCalledWith("run-1", selection);
  });

  it("covers the chat while a menu overlaps it, and reports only transitions", async () => {
    await selectChat();
    emit("live");
    const menu = document.createElement("div");
    menu.setAttribute("role", "menu");
    await act(async () => {
      document.body.append(menu);
      await Promise.resolve();
    });
    expect(fake.views.setOverlay.mock.calls).toEqual([[true]]);
    expect(screen.getByTestId("agent-chat-skeleton")).toBeInTheDocument();
    await act(async () => {
      menu.remove();
      await Promise.resolve();
    });
    expect(fake.views.setOverlay.mock.calls).toEqual([[true], [false]]);
    expect(screen.queryByTestId("agent-chat-skeleton")).toBeNull();
  });

  it("links to the chat in browser development", async () => {
    fake.desktop = false;
    render(<ChatTabBody runId="run-1" selected />);
    await act(async () => {});
    const link = screen.getByRole("link", { name: "Open this chat" });
    expect(link).toHaveAttribute("href", "http://127.0.0.1:3773/env-1/thread-1");
    expect(link).toHaveAttribute("target", "_blank");
    expect(link).toHaveAttribute("rel", "noopener noreferrer");
    expect(screen.getByRole("status")).toHaveTextContent("Chat opens in the browser");
  });
});

describe("ChatTabBody for a hosted chat", () => {
  const host = (state: ChatHostStatus["state"], extra: Partial<ChatHostStatus> = {}) =>
    act(() => fake.host({ state, reason: null, found: null, expected: null, ...extra }));

  beforeEach(() => {
    fake.desktop = true;
    vi.clearAllMocks();
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue(
      { left: 0, top: 0, right: 400, bottom: 300, width: 400, height: 300, x: 0, y: 0 } as DOMRect,
    );
  });

  afterEach(() => {
    resetChatViewStateForTests();
    resetChatOverlayForTests();
    resetChatEndpointForTests();
    resetChatHostStatusForTests();
    resetChatHostInstallForTests();
    fake.install = undefined;
    resetOutsideActivityAcknowledgementsForTests();
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  async function selectHosted() {
    render(<ChatTabBody runId="chat-1" selected hosted />);
    await act(async () => {});
  }

  /** A T3 build named by TICKETRY_T3_EXECUTABLE: today's host copy (D-51). */
  async function selectExternalHosted() {
    fake.install = fakeInstallRuntime(installStatus("external")).runtime;
    await selectHosted();
    await act(async () => {});
  }

  it("never offers a host restart while checking, and says an external host's status is unknown after the wait", async () => {
    vi.useFakeTimers();
    await selectExternalHosted();
    expect(screen.getByRole("status")).toHaveAttribute("data-state", "host-checking");
    expect(screen.queryByRole("button")).toBeNull();
    act(() => vi.advanceTimersByTime(CHAT_HOST_CHECK_TIMEOUT_MS));
    expect(screen.getByRole("status")).toHaveAttribute("data-state", "host-unknown");
    expect(screen.getByRole("status")).toHaveTextContent("Chat host status unknown");
    expect(screen.queryByRole("button", { name: "Retry" })).toBeNull();
    host("off");
    expect(screen.getByRole("status")).toHaveAttribute("data-state", "host-off");
  });

  it("checks again without restarting an external host, and opens the chat once the endpoint is served", async () => {
    vi.useFakeTimers();
    await selectExternalHosted();
    act(() => vi.advanceTimersByTime(CHAT_HOST_CHECK_TIMEOUT_MS));
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Check again" })));
    expect(fake.restartHost).not.toHaveBeenCalled();
    expect(screen.getByRole("status")).toHaveAttribute("data-state", "loading");
  });

  it("clears the outside-activity mark once per mark while the chat is opened", async () => {
    const view = render(
      <ChatTabBody runId="chat-1" selected hosted outsideActivityAt="2026-12-08T01:00:00Z" />,
    );
    await act(async () => {});
    expect(fake.acknowledge).toHaveBeenCalledTimes(1);
    expect(fake.acknowledge).toHaveBeenCalledWith("chat-1");

    // Reselecting the same chat with the same mark sends nothing more.
    view.unmount();
    render(<ChatTabBody runId="chat-1" selected hosted outsideActivityAt="2026-12-08T01:00:00Z" />);
    await act(async () => {});
    expect(fake.acknowledge).toHaveBeenCalledTimes(1);
  });

  it("clears a mark that arrives while the chat is already open", async () => {
    const view = render(<ChatTabBody runId="chat-1" selected hosted outsideActivityAt={null} />);
    await act(async () => {});
    expect(fake.acknowledge).not.toHaveBeenCalled();
    view.rerender(<ChatTabBody runId="chat-1" selected hosted outsideActivityAt="2026-12-08T02:00:00Z" />);
    await act(async () => {});
    expect(fake.acknowledge).toHaveBeenCalledTimes(1);
  });

  it("neither takes the keyboard nor clears the mark while a keyboard move only previews it", async () => {
    const view = render(
      <ChatTabBody runId="chat-1" selected hosted preview outsideActivityAt="2026-12-08T01:00:00Z" />,
    );
    await act(async () => {});
    host("ready");
    act(() => fake.emit({ runId: "chat-1", selection: lastSelection(), state: "live" }));
    expect(fake.views.focus).not.toHaveBeenCalled();
    expect(fake.acknowledge).not.toHaveBeenCalled();

    // Engaging the previewed chat (Right, a click) opens it: focus and acknowledgement follow.
    view.rerender(
      <ChatTabBody runId="chat-1" selected hosted outsideActivityAt="2026-12-08T01:00:00Z" />,
    );
    await act(async () => {});
    expect(fake.views.focus).toHaveBeenCalledTimes(1);
    expect(fake.acknowledge).toHaveBeenCalledTimes(1);
  });

  it("does not clear the mark of a chat whose tab is not shown", async () => {
    render(<ChatTabBody runId="chat-1" selected={false} hosted outsideActivityAt="2026-12-08T01:00:00Z" />);
    await act(async () => {});
    expect(fake.acknowledge).not.toHaveBeenCalled();
  });

  it("names what to set when an external host is off, with no Retry", async () => {
    await selectExternalHosted();
    host("off");
    expect(screen.getByRole("status")).toHaveAttribute("data-state", "host-off");
    expect(screen.getByRole("status")).toHaveTextContent("TICKETRY_T3_EXECUTABLE");
    expect(screen.queryByRole("button", { name: "Retry" })).toBeNull();
  });

  it("names no variable for the managed host, and offers Restart chat host once the status stays unknown", async () => {
    vi.useFakeTimers();
    fake.install = fakeInstallRuntime(installStatus("installed")).runtime;
    await selectHosted();
    await act(async () => {});
    act(() => vi.advanceTimersByTime(CHAT_HOST_CHECK_TIMEOUT_MS));
    expect(screen.getByRole("status")).toHaveTextContent(
      "Ticketry could not reach the chat host. Restart it, or restart Ticketry.",
    );
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Restart chat host" })));
    expect(fake.restartHost).toHaveBeenCalledTimes(1);
    host("off");
    expect(screen.getByRole("status")).not.toHaveTextContent("TICKETRY_T3_EXECUTABLE");
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("shows the install state ahead of the host's, with its Download action", async () => {
    const install = fakeInstallRuntime(installStatus("notInstalled"));
    fake.install = install.runtime;
    await selectHosted();
    await act(async () => {});
    host("off");
    expect(screen.getByRole("status")).toHaveAttribute("data-state", "host-install");
    expect(screen.getByRole("status")).toHaveTextContent("Chat host is not installed.");
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Download chat host (150 MB)" })));
    expect(install.calls).toEqual(["install"]);
    act(() => install.emit(installStatus("downloading")));
    expect(screen.getByRole("status")).toHaveTextContent("Downloading chat host — 39%");
    expect(screen.getByRole("progressbar")).toHaveAttribute("aria-valuenow", "39");
    expect(screen.queryByRole("button")).toBeNull();
    act(() => install.emit(installStatus("installed")));
    expect(screen.getByRole("status")).toHaveAttribute("data-state", "host-off");
  });

  it("offers Retry for a stopped host, which asks the host to come up again", async () => {
    await selectHosted();
    host("failed", { reason: "gaveUp" });
    expect(screen.getByRole("status")).toHaveTextContent("Chat host stopped: it failed to start five times in a row.");
    expect(screen.getByTestId("agent-chat-icon-error")).toBeInTheDocument();
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Retry" })));
    expect(fake.restartHost).toHaveBeenCalledTimes(1);
  });

  it("names both versions on a mismatch, with no Retry", async () => {
    await selectHosted();
    host("versionMismatch", { found: "0.0.21", expected: "0.0.22" });
    expect(screen.getByRole("status")).toHaveTextContent("found 0.0.21, expected 0.0.22");
    expect(screen.queryByRole("button", { name: "Retry" })).toBeNull();
  });

  it("shows the view's own state once the host is ready", async () => {
    await selectHosted();
    host("ready");
    act(() => fake.emit({ runId: "chat-1", selection: lastSelection(), state: "thread-missing" }));
    expect(screen.getByRole("status")).toHaveAttribute("data-state", "thread-missing");
  });

  it("tells a browser that hosted chats need the desktop app", async () => {
    fake.desktop = false;
    await selectHosted();
    expect(screen.getByRole("status")).toHaveTextContent("Hosted chats open in the desktop app.");
    expect(screen.queryByRole("link")).toBeNull();
  });
});
