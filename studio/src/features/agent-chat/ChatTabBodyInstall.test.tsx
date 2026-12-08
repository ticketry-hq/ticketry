import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AgentChatStateEvent, ChatHostStatus } from "../../runtime";
import { failedStatus, fakeInstallRuntime, installStatus } from "../../test/chatHostInstallFixture";
import { resetChatHostInstallForTests } from "./chatHostInstall";
import { resetChatHostStatusForTests } from "./chatHostStatus";
import { ChatTabBody } from "./ChatTabBody";
import { resetChatEndpointForTests } from "./chatEndpoint";
import { resetChatOverlayForTests } from "./useChatOverlayOcclusion";
import { resetChatViewStateForTests } from "./useChatViewState";
import { resetOutsideActivityAcknowledgementsForTests } from "./useOutsideActivityAcknowledgement";

/** A hosted chat's body while the chat host is being installed (Phase 5, D-43). */
const fake = vi.hoisted(() => {
  let hostListener: ((status: ChatHostStatus) => void) | null = null;
  return {
    views: {
      select: vi.fn(async () => {}),
      place: vi.fn(async () => {}),
      deselect: vi.fn(async () => {}),
      setOverlay: vi.fn(async () => {}),
      focus: vi.fn(async () => {}),
      close: vi.fn(async () => {}),
      subscribeState: vi.fn(async (_next: (event: AgentChatStateEvent) => void) => () => {}),
    },
    subscribeHostStatus: vi.fn(async (next: (status: ChatHostStatus) => void) => {
      hostListener = next;
      return () => {};
    }),
    host: (status: ChatHostStatus) => hostListener?.(status),
    install: undefined as unknown,
  };
});

vi.mock("../agents/terminal", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../agents/terminal")>()),
  acknowledgeChatOutsideActivity: vi.fn(async () => {}),
}));

vi.mock("../../runtime", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../runtime")>()),
  studioRuntime: () => ({
    agentChat: {
      endpoint: async () => ({ origin: "http://127.0.0.1:3773", environmentId: "env-1", threads: {} }),
      views: fake.views,
      subscribeHostStatus: fake.subscribeHostStatus,
      restartHost: vi.fn(async () => true),
      install: fake.install,
    },
  }),
}));

const panel = () => screen.getByTestId("agent-chat-state");
const liveText = () => [...screen.getByTestId("agent-chat-body").querySelectorAll('[role="status"],[role="alert"]')]
  .map((node) => node.textContent)
  .join("|");

async function selectHosted(install: ReturnType<typeof fakeInstallRuntime>) {
  fake.install = install.runtime;
  render(<ChatTabBody runId="chat-1" selected hosted />);
  await act(async () => {});
  await act(async () => {});
  act(() => fake.host({ state: "off", reason: null, found: null, expected: null }));
}

describe("ChatTabBody while the chat host is being installed", () => {
  beforeEach(() => {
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
    vi.restoreAllMocks();
  });

  it("shows the install state ahead of the host's, with its Download action", async () => {
    const install = fakeInstallRuntime(installStatus("notInstalled"));
    await selectHosted(install);
    expect(panel()).toHaveAttribute("data-state", "host-install");
    expect(panel()).toHaveTextContent("Chat host is not installed.");
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Download chat host (150 MB)" })));
    expect(install.calls).toEqual(["install"]);
    act(() => install.emit(installStatus("downloading")));
    expect(panel()).toHaveTextContent("Downloading chat host — 39%");
    expect(screen.getByRole("progressbar")).toHaveAttribute("aria-valuenow", "39");
    expect(screen.queryByRole("button")).toBeNull();
    act(() => install.emit(installStatus("installed")));
    expect(panel()).toHaveAttribute("data-state", "host-off");
    expect(panel()).toContainElement(screen.getByRole("status"));
  });

  // A live region added in the same render as its text is often not read, so
  // the panel's regions stay mounted across every state and only their text changes.
  it("reads each state change from live regions already on the page", async () => {
    const install = fakeInstallRuntime(installStatus("downloading"));
    await selectHosted(install);
    const status = within(panel()).getByRole("status");
    const alert = within(panel()).getByRole("alert");
    expect(status).toHaveTextContent("Downloading chat host");
    act(() => install.emit(installStatus("downloading", { received: 60_000_000 })));
    expect(status.textContent).toBe("Downloading chat host");
    act(() => install.emit(installStatus("installed")));
    expect(panel()).toHaveAttribute("data-state", "host-off");
    expect(within(panel()).getByRole("status")).toBe(status);
    expect(status).toHaveTextContent("Ticketry could not reach the chat host.");
    act(() => install.emit(installStatus("damaged")));
    expect(panel()).toHaveAttribute("data-state", "host-install");
    expect(within(panel()).getByRole("status")).toBe(status);
    expect(status).not.toHaveTextContent("Ticketry could not reach the chat host.");
    act(() => install.emit(failedStatus("offline")));
    expect(within(panel()).getByRole("alert")).toBe(alert);
    expect(alert).not.toHaveTextContent(/^$/);
    expect(status).toHaveTextContent(/^$/);
  });

  // #9: a percent change is not a state change, so nothing is read out.
  it("announces the download once, not each percent", async () => {
    const install = fakeInstallRuntime(installStatus("downloading"));
    await selectHosted(install);
    const before = liveText();
    expect(before).toContain("Downloading chat host");
    act(() => install.emit(installStatus("downloading", { received: 60_000_000 })));
    expect(panel()).toHaveTextContent("Downloading chat host — 40%");
    expect(liveText()).toBe(before);
    act(() => install.emit(installStatus("unpacking")));
    expect(liveText()).not.toBe(before);
  });

  // #8: the working state has no button, so the clicked one unmounts.
  it("keeps the keyboard in the chat when Download goes away, then moves it to Retry", async () => {
    const install = fakeInstallRuntime(installStatus("notInstalled"));
    await selectHosted(install);
    const download = screen.getByRole("button", { name: "Download chat host (150 MB)" });
    download.focus();
    await act(async () => fireEvent.click(download));
    act(() => install.emit(installStatus("downloading")));
    expect(document.activeElement).toBe(panel());
    act(() => install.emit(failedStatus("offline")));
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Retry" }));
  });
});
