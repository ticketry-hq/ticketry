import { screen, within } from "@testing-library/react";

import type { DemoMac } from "../../../demo/demoMac";
import { renderDemoPhone, tap } from "../../../demo/renderDemoPhone";
import { setWindowWidth, SIDEWAYS } from "../../../demo/windowWidth";
import type { Place } from "../../../navigation/navigationStack";

/** For tests: a demo ticket, by its number or place, in the iPad's layout. */
export async function openOnIpad(at: number | Place, arrange?: (mac: DemoMac) => void) {
  localStorage.clear();
  setWindowWidth(SIDEWAYS);
  const place: Place = typeof at === "number" ? { screen: "ticket", ticketId: `t-${at}` } : at;
  const phone = renderDemoPhone(place, arrange);
  await screen.findByRole("button", { name: /^Actions for/ });
  return phone;
}

export const sheet = (name?: string | RegExp) => within(screen.getByRole("dialog", name ? { name } : {}));
export const region = (name: string) => within(screen.getByRole("region", { name }));

/** Panels load when they are first asked for. */
export async function openPanel(press: () => HTMLElement, name: string | RegExp) {
  tap(press());
  return within(await screen.findByRole("dialog", { name }));
}
