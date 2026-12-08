import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, vi } from "vitest";
import type { ChatHostStatus, PhoneOverview } from "../../runtime";
import {
  hostStatus,
  installPhoneRuntime,
  phoneOverview,
  uninstallPhoneRuntime,
  type FakePhoneHost,
} from "../../test/phoneAccessFixture";
import { resetChatHostStatusForTests } from "../agent-chat/chatHostStatus";
import { resetPhoneAccessStoreForTests } from "./phoneAccessStore";
import { PhonePairingPanel } from "./PhonePairingPanel";

/** Resets the stores and the runtime around each Phone panel test. */
export function usePhonePanelTestLifecycle(): void {
  beforeEach(() => {
    vi.spyOn(console, "warn").mockImplementation(() => {});
    resetChatHostStatusForTests();
    resetPhoneAccessStoreForTests();
  });
  afterEach(() => {
    cleanup();
    uninstallPhoneRuntime();
    resetPhoneAccessStoreForTests();
    resetChatHostStatusForTests();
    vi.useRealTimers();
    vi.restoreAllMocks();
  });
}

/** Renders Settings > Phone over a fake desktop and waits for the route. */
export async function renderPhonePanel(
  overrides: Partial<PhoneOverview> = {},
  status: ChatHostStatus = hostStatus("ready"),
): Promise<FakePhoneHost> {
  const fake = installPhoneRuntime(phoneOverview({ host: status, ...overrides }), status);
  render(<PhonePairingPanel />);
  await screen.findByRole("radiogroup", { name: "How your phone reaches this Mac" });
  return fake;
}
