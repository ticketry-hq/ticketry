import { useEffect, useRef, useState } from "react";

import { PhoneDataProvider } from "../data/phoneData";
import { PhoneLinkError } from "../link/phoneLink";
import { placeInHistory } from "../navigation/usePhoneNavigation";
import { PairingScreen } from "../screens/PairingScreen";
import { PhoneShell } from "../screens/PhoneShell";
import { DemoMac } from "./demoMac";
import {
  arrangeUsual,
  DEMO_SCENARIOS,
  PAIRING_SCENARIOS,
  type DemoScenario,
} from "./demoScenarios";
import { useDemoPhoneData } from "./useDemoPhoneData";
import "../phone.css";

/**
 * The whole phone app on invented data, opened in one named situation:
 * `phone.html?demo=question`. Unknown names open home.
 */
export function PhoneDemo({ scenario }: { scenario: string }) {
  const [paired, setPaired] = useState(!(PAIRING_SCENARIOS as readonly string[]).includes(scenario));
  if (paired) return <DemoPhone scenario={scenario} onDisconnected={() => setPaired(false)} />;
  return (
    <PairingScreen
      notice={
        scenario === "removed"
          ? "This phone was removed from Studio Mac. Pair again to continue."
          : null
      }
      link={{
        pair: async ({ address, code }) => {
          await new Promise((resolve) => setTimeout(resolve, 700));
          // A code of only X is the demo's wrong code.
          if (/^X{4}-X{4}$/.test(code)) throw new PhoneLinkError("code_refused", "Refused.");
          return { address, macId: "demo", macName: "Studio Mac" };
        },
      }}
      onPaired={() => setPaired(true)}
    />
  );
}

function DemoPhone({ scenario, onDisconnected }: { scenario: string; onDisconnected: () => void }) {
  const setup: DemoScenario = (DEMO_SCENARIOS as Record<string, DemoScenario>)[scenario] ?? {};
  const [mac] = useState(() => {
    const created = new DemoMac();
    arrangeUsual(created);
    setup.arrange?.(created);
    if (setup.at) placeInHistory(setup.at);
    return created;
  });
  usePressed(setup.press);
  return (
    <PhoneDataProvider value={useDemoPhoneData(mac)}>
      <PhoneShell
        justPaired={(PAIRING_SCENARIOS as readonly string[]).includes(scenario)}
        onDisconnected={onDisconnected}
      />
    </PhoneDataProvider>
  );
}

/** Presses the named buttons one after another, as a person opening this situation would. */
function usePressed(names: readonly string[] = []): void {
  const left = useRef([...names]);
  useEffect(() => {
    let frame = 0;
    let tries = 0;
    const press = () => {
      const name = left.current[0];
      if (!name) return;
      const buttons = [...document.querySelectorAll<HTMLButtonElement>(".phone button")];
      const label = (button: HTMLElement) => button.getAttribute("aria-label") ?? button.innerText;
      const button = buttons.find((one) => !one.disabled && label(one).trim() === name);
      // The layouts with a left column load after the first screen.
      if (button || ++tries > 180) {
        left.current.shift();
        tries = 0;
        button?.click();
      }
      frame = requestAnimationFrame(press);
    };
    frame = requestAnimationFrame(press);
    return () => cancelAnimationFrame(frame);
  }, []);
}
