import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ModalHost } from "../app/modal/ModalHost";
import { useModalStore } from "../app/modal/modalStore";
import { StudioFooter } from "../app/shell/StudioFooter";
import { resetChatHostStatusForTests } from "../features/agent-chat/chatHostStatus";
import { resetChatHostInstallForTests } from "../features/agent-chat/chatHostInstall";
import { resetPhoneAccessStoreForTests } from "../features/phone-pairing/phoneAccessStore";
import { fakeInstallRuntime, installStatus } from "./chatHostInstallFixture";
import { PhoneAccessFailure } from "../runtime";
import {
  hostStatus,
  installPhoneRuntime,
  phoneDevice,
  phoneOverview,
  uninstallPhoneRuntime,
  type FakePhoneHost,
} from "./phoneAccessFixture";

// Acceptance for Settings > Phone as the page sees it: the footer, the
// Settings dialog and the Phone panel are the real ones; the desktop's six
// phone commands and the chat host status are faked at the runtime boundary.
// No live t3 runs here.

const providers = vi.hoisted(() => ({
  capabilities: [
    {
      agent: "claude",
      accepts_model: true,
      accepts_any_model: false,
      model_aliases: ["sonnet"],
      model_prefixes: ["claude-"],
      reasoning_levels: ["high"],
    },
  ],
  catalog: {
    activated_providers: ["claude"] as const,
    global_default: { provider: "claude" as const, model: "sonnet", reasoning: "high" },
  },
}));

vi.mock("../features/workflows/providerQueries", async () => {
  const { providerCatalogHoldingStub } = await import("./providerCatalogHoldingStub");
  const queries = {
    setProviderCapabilities: vi.fn(),
    loadProviderCapabilities: async () => providers.capabilities,
    loadConfigurableProviderCapabilities: async () => providers.capabilities,
    getProviderCapabilitiesSnapshot: () => providers.capabilities,
    loadProviderCatalog: async () => providers.catalog,
    updateProviderCatalog: async (value: unknown) => value,
    useProviderCatalogQuery: () => ({ data: providers.catalog, isLoading: false, isError: false }),
    useProviderCapabilitiesQuery: () => ({ data: providers.capabilities, isLoading: false, isError: false }),
  };
  return { ...queries, ...providerCatalogHoldingStub(queries as never) };
});

async function openPhoneSettings(): Promise<HTMLElement> {
  render(
    <>
      <StudioFooter />
      <ModalHost />
    </>,
  );
  fireEvent.click(screen.getByRole("button", { name: "Open Settings" }));
  const dialog = await screen.findByRole("dialog", { name: "Studio settings" });
  fireEvent.click(within(dialog).getByRole("tab", { name: "Phone and iPad" }));
  await within(dialog).findByRole("heading", { name: "Phone and iPad" });
  return dialog;
}

describe("overhaul acceptance — phone pairing", () => {
  let fake: FakePhoneHost;

  beforeEach(() => {
    vi.spyOn(console, "warn").mockImplementation(() => {});
    useModalStore.setState({ modalStack: [], presentedNoticeIds: new Set() });
    resetChatHostStatusForTests();
    resetPhoneAccessStoreForTests();
  });

  afterEach(() => {
    cleanup();
    uninstallPhoneRuntime();
    resetPhoneAccessStoreForTests();
    resetChatHostStatusForTests();
    resetChatHostInstallForTests();
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("[overhaul-936] pairs a phone from Settings > Phone: the code shows, a check finds the phone, the code goes and the phone is listed", async () => {
    fake = installPhoneRuntime(phoneOverview({ devices: [] }));
    fake.phone.checkPairing.mockResolvedValue({ state: "paired", devices: [phoneDevice("new-phone")] });
    const dialog = await openPhoneSettings();
    expect(within(dialog).getByText("This Mac reaches the chat host at this address.", { exact: false })).toBeTruthy();

    vi.useFakeTimers({ shouldAdvanceTime: true });
    fireEvent.click(within(dialog).getByRole("button", { name: "Show pairing code" }));
    expect(await within(dialog).findByRole("img", { name: /Pairing code for the T3 app/ })).toBeTruthy();
    await act(async () => { await vi.advanceTimersByTimeAsync(4000); });

    expect(fake.phone.checkPairing).toHaveBeenCalledWith("pair-1");
    expect(within(dialog).queryByRole("img")).toBeNull();
    expect(within(dialog).getByText("Phone paired.")).toBeTruthy();
    expect(within(within(dialog).getByRole("list", { name: "Paired phones" })).getByText("iPhone · iOS 18")).toBeTruthy();
    expect(fake.phone.withdrawPairing).not.toHaveBeenCalled();
  });

  it("[overhaul-937] withdraws a shown code once when the chat host fails, and shows the failure with Retry", async () => {
    fake = installPhoneRuntime();
    const dialog = await openPhoneSettings();
    fireEvent.click(within(dialog).getByRole("button", { name: "Show pairing code" }));
    await within(dialog).findByRole("img", { name: /Pairing code for the T3 app/ });

    act(() => fake.report(hostStatus("failed", "gaveUp")));

    expect(fake.phone.withdrawPairing).toHaveBeenCalledTimes(1);
    expect(fake.phone.withdrawPairing).toHaveBeenCalledWith("pair-1");
    expect(within(dialog).queryByRole("img")).toBeNull();
    const host = within(dialog).getByRole("group", { name: "Chat host" });
    expect(within(host).getByRole("button", { name: "Retry" })).toBeTruthy();
    expect(within(dialog).getByText("Pairing and paired phones appear when the chat host is running.")).toBeTruthy();
  });

  it("[overhaul-938] revokes a phone after a confirm, and keeps it with Retry when the revoke fails", async () => {
    fake = installPhoneRuntime(phoneOverview({
      devices: [phoneDevice("a"), phoneDevice("b", { deviceType: "iPad", os: "iPadOS 18" })],
    }));
    fake.phone.revokeDevice
      .mockResolvedValueOnce({ outcome: "revoked", devices: [phoneDevice("b", { deviceType: "iPad", os: "iPadOS 18" })] })
      .mockRejectedValueOnce(new PhoneAccessFailure("timedOut"));
    const dialog = await openPhoneSettings();

    fireEvent.click(within(dialog).getByRole("button", { name: "Revoke iPhone · iOS 18" }));
    const keep = within(dialog).getByRole("button", { name: "Keep" });
    fireEvent.keyDown(keep, { key: "Escape" });
    expect(screen.getByRole("dialog", { name: "Studio settings" })).toBeTruthy();
    expect(fake.phone.revokeDevice).not.toHaveBeenCalled();

    fireEvent.click(within(dialog).getByRole("button", { name: "Revoke iPhone · iOS 18" }));
    fireEvent.click(within(dialog).getByRole("button", { name: "Revoke iPhone · iOS 18" }));
    await waitFor(() => expect(within(dialog).queryByText("iPhone · iOS 18")).toBeNull());
    expect(fake.phone.revokeDevice).toHaveBeenCalledWith("a");

    fireEvent.click(within(dialog).getByRole("button", { name: "Revoke iPad · iPadOS 18" }));
    fireEvent.click(within(dialog).getByRole("button", { name: "Revoke iPad · iPadOS 18" }));
    expect(await within(dialog).findByText(/Could not revoke this phone/)).toBeTruthy();
    expect(within(dialog).getByText("iPad · iPadOS 18")).toBeTruthy();
    expect(within(dialog).getByRole("button", { name: "Retry" })).toBeTruthy();
  });
  it("[overhaul-944] in an attached launch the Phone panel says the phone pairs with T3 Code itself and calls no pairing or device command", async () => {
    const install = fakeInstallRuntime(installStatus("attached"));
    fake = installPhoneRuntime(async () => {
      throw new PhoneAccessFailure("noChatHost.attached");
    }, hostStatus("off"), install.runtime);
    const dialog = await openPhoneSettings();

    expect(await within(dialog).findByText("Your phone pairs with T3 Code itself. In T3 Code, open Settings > Sharing & access.")).toBeTruthy();
    expect(within(dialog).queryByRole("radiogroup", { name: "How your phone reaches this Mac" })).toBeNull();
    expect(within(dialog).queryByRole("button", { name: /pairing code/ })).toBeNull();
    expect(within(dialog).queryByRole("button", { name: /^Revoke / })).toBeNull();
    for (const command of [fake.phone.saveRoute, fake.phone.createPairing, fake.phone.checkPairing, fake.phone.withdrawPairing, fake.phone.revokeDevice]) {
      expect(command).not.toHaveBeenCalled();
    }
  });
});
