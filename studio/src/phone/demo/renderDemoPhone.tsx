import { configure, fireEvent, render, screen } from "@testing-library/react";

import { PhoneDataProvider } from "../data/phoneData";
import type { Place } from "../navigation/navigationStack";
import { placeInHistory } from "../navigation/usePhoneNavigation";
import { PhoneShell } from "../screens/PhoneShell";
import { DemoMac } from "./demoMac";
import { arrangeUsual } from "./demoScenarios";
import { useDemoPhoneData } from "./useDemoPhoneData";

// The iPad's parts load when first shown, which takes over a second on a busy machine.
configure({ asyncUtilTimeout: 5000 });

function DemoShell({ mac }: { mac: DemoMac }) {
  return (
    <PhoneDataProvider value={useDemoPhoneData(mac)}>
      <PhoneShell onDisconnected={() => {}} />
    </PhoneDataProvider>
  );
}

/** For tests: the real app on a demo Mac that answers at once and then stays still. */
export function renderDemoPhone(at?: Place, arrange?: (mac: DemoMac) => void) {
  const mac = new DemoMac({ answer: 0, start: 0, step: 1e8 });
  arrangeUsual(mac);
  arrange?.(mac);
  if (at) placeInHistory(at);
  return { mac, ...render(<DemoShell mac={mac} />) };
}

/** A real tap also focuses what it hits, which `fireEvent` alone does not. */
export function tap(element: HTMLElement): void {
  element.focus();
  fireEvent.click(element);
}

export const button = (name: string | RegExp) => screen.getByRole("button", { name });

/** The rows on screen, in order, as `title | details | status`. */
export function rows(container: HTMLElement): string[] {
  return [...container.querySelectorAll(".item")].map((row) =>
    [row.querySelector("b"), row.querySelector("small"), row.querySelector(".chip")]
      .map((part) => part?.textContent ?? "")
      .join(" | "),
  );
}
