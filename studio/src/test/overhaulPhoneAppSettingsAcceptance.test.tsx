import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ModalHost } from "../app/modal/ModalHost";
import { useModalStore } from "../app/modal/modalStore";
import { StudioFooter } from "../app/shell/StudioFooter";
import { resetPhoneLinkStoreForTests } from "../features/phone-link/phoneLinkStore";
import { installPhoneLink, linkedPhone, phoneLinkStatus, uninstallPhoneLink } from "./phoneLinkFixture";

// Acceptance for Settings > Phone's own part: the footer, the Settings dialog
// and both phone sections are the real ones; the desktop's four phone link
// commands are faked at the runtime boundary. No phone and no port are used.

const providers = vi.hoisted(() => ({
  capabilities: [],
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
  await within(dialog).findByRole("heading", { name: "Ticketry on your phone and iPad" });
  return dialog;
}

describe("overhaul acceptance — Ticketry phone app settings", () => {
  beforeEach(() => {
    vi.spyOn(console, "warn").mockImplementation(() => {});
    useModalStore.setState({ modalStack: [], presentedNoticeIds: new Set() });
    resetPhoneLinkStoreForTests();
  });

  afterEach(() => {
    cleanup();
    vi.useRealTimers();
    vi.unstubAllEnvs();
    vi.restoreAllMocks();
    uninstallPhoneLink();
    resetPhoneLinkStoreForTests();
  });

  it("[overhaul-1002] turns the phone app on, pairs a phone with a typed code and removes it after a confirm", async () => {
    const link = installPhoneLink(phoneLinkStatus({ enabled: false, listening: false }));
    const dialog = await openPhoneSettings();
    fireEvent.click(await within(dialog).findByRole("switch", { name: "Let the Ticketry phone app connect to this Mac" }));

    vi.useFakeTimers({ shouldAdvanceTime: true });
    fireEvent.click(await within(dialog).findByRole("button", { name: "Add phone" }));
    expect(await within(dialog).findByText("ABCD-2345")).toBeTruthy();
    link.current = { ...link.current, devices: [linkedPhone("p-1", { name: "Pocket phone" })] };
    await act(async () => { await vi.advanceTimersByTimeAsync(2000); });
    expect(within(dialog).queryByText("ABCD-2345")).toBeNull();
    expect(within(dialog).getByText("Paired with Pocket phone.")).toBeTruthy();

    fireEvent.click(within(dialog).getByRole("button", { name: "Remove Pocket phone" }));
    // Escape answers the question, not the dialog behind it.
    fireEvent.keyDown(within(dialog).getByRole("button", { name: "Keep" }), { key: "Escape" });
    expect(screen.getByRole("dialog", { name: "Studio settings" })).toBeTruthy();
    expect(link.removeDevice).not.toHaveBeenCalled();
    fireEvent.click(within(dialog).getByRole("button", { name: "Remove Pocket phone" }));
    fireEvent.click(within(dialog).getByRole("button", { name: "Remove Pocket phone" }));
    await waitFor(() => expect(within(dialog).getByText("No phone is paired yet.")).toBeTruthy());
    expect(link.removeDevice).toHaveBeenCalledWith("p-1");
  });

  it("[overhaul-1003] keeps Ticketry's phone app and T3 Code's apart, and offers Ticketry's in a build with no T3 chat", async () => {
    installPhoneLink();
    const both = await openPhoneSettings();
    const headings = within(both).getAllByRole("heading", { level: 2 }).map((heading) => heading.textContent);
    expect(headings.indexOf("Ticketry on your phone and iPad")).toBeLessThan(headings.indexOf("T3 Code on your phone"));
    expect(headings).toContain("T3 Code on your phone");
    expect(within(both).getByText(/The T3 Code app pairs separately, further down\./)).toBeTruthy();
    cleanup();
    useModalStore.setState({ modalStack: [], presentedNoticeIds: new Set() });

    vi.stubEnv("PROD", true);
    vi.stubEnv("VITE_TICKETRY_AGENT_CHAT", "");
    const own = await openPhoneSettings();
    expect(within(own).queryByRole("heading", { name: "T3 Code on your phone" })).toBeNull();
    expect(own.textContent).not.toContain("T3 Code");
    expect(await within(own).findByRole("button", { name: "Add phone" })).toBeTruthy();
  });
});
