import { useCallback, useEffect, useState } from "react";

import { LivePhoneData } from "./data/LivePhoneData";
import type { PairedMac, PhoneLink } from "./link/phoneLink";
import { forgetPlace } from "./navigation/usePhoneNavigation";
import { PairingScreen } from "./screens/PairingScreen";
import { PhoneShell } from "./screens/PhoneShell";
import { isIpad } from "./parts/device";
import "./phone.css";

type Pairing =
  /** The phone is still reading its own storage; a moment, so nothing is drawn. */
  | { readonly step: "checking" }
  | { readonly step: "unpaired"; readonly notice: string | null }
  | { readonly step: "paired"; readonly mac: PairedMac; readonly justNow: boolean };

/** The phone app: pairing until there is a Mac, then that Mac's board. */
export function PhoneApp({ link }: { link: PhoneLink }) {
  const [pairing, setPairing] = useState<Pairing>({ step: "checking" });

  useEffect(() => {
    let current = true;
    link.paired().then(
      (mac) =>
        current &&
        setPairing(mac ? { step: "paired", mac, justNow: false } : { step: "unpaired", notice: null }),
      () =>
        current &&
        setPairing({ step: "unpaired", notice: "The last pairing could not be read. Pair again." }),
    );
    return () => {
      current = false;
    };
  }, [link]);

  const unpair = useCallback((notice: string | null) => {
    forgetPlace();
    setPairing({ step: "unpaired", notice });
  }, []);

  if (pairing.step === "checking") return <div className="phone" />;
  if (pairing.step === "unpaired") {
    return (
      <PairingScreen
        link={link}
        notice={pairing.notice}
        onPaired={(mac) => setPairing({ step: "paired", mac, justNow: true })}
      />
    );
  }
  const { mac, justNow } = pairing;
  return (
    <LivePhoneData key={mac.macId} link={link} mac={mac} onRemoved={() => unpair(removedNotice(mac.macName))}>
      <PhoneShell justPaired={justNow} onDisconnected={() => unpair(null)} />
    </LivePhoneData>
  );
}

const removedNotice = (macName: string) =>
  `This ${isIpad() ? "iPad" : "phone"} was removed from ${macName}. Pair again to continue.`;
