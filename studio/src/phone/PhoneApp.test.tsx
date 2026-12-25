import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ReactNode } from "react";

import { PhoneDataProvider } from "./data/phoneData";
import { DemoMac } from "./demo/demoMac";
import { button, tap } from "./demo/renderDemoPhone";
import { useDemoPhoneData } from "./demo/useDemoPhoneData";
import {
  PHONE_LINK_DEFAULT_ADDRESS,
  PhoneLinkError,
  type PairedMac,
  type PhoneLink,
} from "./link/phoneLink";
import { PhoneApp } from "./PhoneApp";

const live = vi.hoisted(() => ({ onRemoved: () => {} }));

// The live data layer has its own tests; here a demo Mac stands in for it.
vi.mock("./data/LivePhoneData", () => ({
  LivePhoneData: ({ onRemoved, children }: { onRemoved: () => void; children: ReactNode }) => {
    live.onRemoved = onRemoved;
    return <PhoneDataProvider value={useDemoPhoneData(mac)}>{children}</PhoneDataProvider>;
  },
}));

const STUDIO: PairedMac = { address: PHONE_LINK_DEFAULT_ADDRESS, macId: "m1", macName: "Studio Mac" };
let mac: DemoMac;

function phoneLink(paired: PairedMac | null) {
  const pair = vi.fn(async () => STUDIO);
  return { link: { paired: async () => paired, pair } as unknown as PhoneLink, pair };
}

beforeEach(() => {
  localStorage.clear();
  mac = new DemoMac();
});

describe("the phone app", () => {
  it("pairs with a pasted code, whatever its case and spacing", async () => {
    const { link, pair } = phoneLink(null);
    render(<PhoneApp link={link} />);
    expect(await screen.findByRole("heading", { name: "Connect your Mac" })).toBeVisible();
    expect(screen.getByText(/direct agents that run commands on your Mac/)).toBeVisible();
    expect(button("Connect")).toBeDisabled();
    fireEvent.change(screen.getByLabelText("Code"), { target: { value: " k7m2 p9qr\n" } });
    expect(screen.getByLabelText("Code")).toHaveValue("K7M2-P9QR");
    tap(button("Connect"));
    expect(await screen.findByText("Studio Mac connected")).toBeVisible();
    expect(pair).toHaveBeenCalledWith({
      address: PHONE_LINK_DEFAULT_ADDRESS, code: "K7M2-P9QR", deviceName: expect.any(String),
    });
  });

  it("pairs with another address", async () => {
    const { link, pair } = phoneLink(null);
    render(<PhoneApp link={link} />);
    tap(await screen.findByRole("button", { name: "Change address" }));
    const address = screen.getByLabelText("Address of your Mac");
    expect(address).toHaveValue(PHONE_LINK_DEFAULT_ADDRESS);
    fireEvent.change(address, { target: { value: " https://mac.example:8443 " } });
    fireEvent.change(screen.getByLabelText("Code"), { target: { value: "K7M2P9QR" } });
    tap(button("Connect"));
    await waitFor(() =>
      expect(pair).toHaveBeenCalledWith(expect.objectContaining({ address: "https://mac.example:8443" })),
    );
    await screen.findByText("Studio Mac connected");
  });

  it.each([
    ["code_refused", /wrong, already used or expired/],
    ["unreachable", /No answer from your Mac/],
    ["needs_update", /Update Ticketry on the Mac first/],
    ["refused", /In its own words/],
  ] as const)("explains %s and keeps the code", async (code, words) => {
    const { link, pair } = phoneLink(null);
    pair.mockRejectedValueOnce(new PhoneLinkError(code, "In its own words."));
    render(<PhoneApp link={link} />);
    fireEvent.change(await screen.findByLabelText("Code"), { target: { value: "K7M2-P9QR" } });
    tap(button("Connect"));
    expect(await screen.findByRole("alert")).toHaveTextContent(words);
    expect(screen.getByLabelText("Code")).toHaveValue("K7M2-P9QR");
    expect(button("Connect")).toBeEnabled();
  });

  it("returns to pairing when the Mac removes this phone, and says so", async () => {
    render(<PhoneApp link={phoneLink(STUDIO).link} />);
    tap(await screen.findByRole("button", { name: /^Recipes.*open/ }));
    live.onRemoved();
    expect(
      await screen.findByText("This phone was removed from Studio Mac. Pair again to continue."),
    ).toBeVisible();
  });

  it("keeps no layout of a Mac that removed it", async () => {
    localStorage.setItem("ticketry.phone.ipad:v1:m1", '{"open":["re"]}');
    render(<PhoneApp link={phoneLink(STUDIO).link} />);
    await screen.findByRole("button", { name: /^Recipes.*open/ });
    live.onRemoved();
    await screen.findByText(/was removed from Studio Mac/);
    expect(localStorage.getItem("ticketry.phone.ipad:v1:m1")).toBeNull();
  });

  it("says what to update when the versions differ, and can leave this Mac", async () => {
    mac.change({ connection: { state: "needs_update" } });
    render(<PhoneApp link={phoneLink(STUDIO).link} />);
    expect(await screen.findByText(/Update Ticketry on Studio Mac first/)).toBeVisible();
    tap(button("Connect another Mac"));
    expect(await screen.findByRole("heading", { name: "Connect your Mac" })).toBeVisible();
    expect(screen.queryByText(/was removed/)).toBeNull();
  });

  it("waits for the tickets, and tries again when they do not come", async () => {
    mac.change({ boardProblem: "loading" });
    render(<PhoneApp link={phoneLink(STUDIO).link} />);
    expect(await screen.findByText("Loading tickets from Studio Mac…")).toBeVisible();
    mac.change({ boardProblem: "failed" });
    tap(await screen.findByRole("button", { name: "Try again" }));
    expect(await screen.findByRole("navigation", { name: "Modules" }, { timeout: 2000 })).toBeVisible();
  });
});
