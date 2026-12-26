import { useState } from "react";

import {
  PHONE_LINK_DEFAULT_ADDRESS,
  PhoneLinkError,
  type PairedMac,
  type PhoneLink,
} from "../link/phoneLink";
import { isIpad } from "../parts/device";
import { formatPairingCode, isWholePairingCode } from "../parts/pairingCode";

/** Pairing is by a code the Mac shows; there is nothing else to do before it. */
export function PairingScreen({
  link,
  notice,
  onPaired,
}: {
  link: Pick<PhoneLink, "pair">;
  /** Why the person is here again, such as a removed phone. */
  notice: string | null;
  onPaired: (mac: PairedMac) => void;
}) {
  const [code, setCode] = useState("");
  const [address, setAddress] = useState(PHONE_LINK_DEFAULT_ADDRESS);
  const [showAddress, setShowAddress] = useState(false);
  const [connecting, setConnecting] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const ready = isWholePairingCode(code) && address.trim() !== "";

  const connect = async () => {
    if (!ready || connecting) return;
    setConnecting(true);
    setProblem(null);
    try {
      onPaired(await link.pair({ address: address.trim(), code, deviceName: deviceName() }));
    } catch (error) {
      setProblem(pairingProblem(error));
      setConnecting(false);
    }
  };

  return (
    <div className="phone">
      <form
        className="pairing"
        onSubmit={(event) => {
          event.preventDefault();
          void connect();
        }}
      >
        <main className="screen">
          {notice && (
            <p className="warn" role="status">
              {notice}
            </p>
          )}
          <h1 className="name">Connect your Mac</h1>
          <p className="p">
            On your Mac, open Ticketry, then Settings, Phone and iPad, and turn on Ticketry on your phone and iPad. Type
            the code it shows.
          </p>
          <label className="field">
            <span>Code</span>
            <input
              type="text"
              className="mono code"
              value={code}
              placeholder="XXXX-XXXX"
              autoComplete="one-time-code"
              autoCorrect="off"
              autoCapitalize="characters"
              spellCheck={false}
              enterKeyHint="go"
              onChange={(event) => setCode(formatPairingCode(event.target.value))}
            />
          </label>
          {showAddress ? (
            <label className="field">
              <span>Address of your Mac</span>
              <input
                type="url"
                value={address}
                autoComplete="off"
                autoCorrect="off"
                autoCapitalize="none"
                spellCheck={false}
                onChange={(event) => setAddress(event.target.value)}
              />
            </label>
          ) : (
            <button type="button" className="inline" onClick={() => setShowAddress(true)}>
              Change address
            </button>
          )}
          {problem && (
            <p className="problem" role="alert">
              {problem}
            </p>
          )}
          <p className="p fine">
            This {isIpad() ? "iPad" : "phone"} will be able to direct agents that run commands on your Mac.
          </p>
        </main>
        <footer className="dock">
          <button type="submit" className="btn" disabled={!ready || connecting}>
            {connecting ? "Connecting…" : "Connect"}
          </button>
        </footer>
      </form>
    </div>
  );
}

function pairingProblem(error: unknown): string {
  if (!(error instanceof PhoneLinkError)) return "Something went wrong. Try again.";
  switch (error.code) {
    case "unreachable":
      return "No answer from your Mac. Check that Ticketry is open there and its phone setting is on.";
    case "code_refused":
      return "That code is wrong, already used or expired. Get a new one on your Mac.";
    case "needs_update":
      return "This app and Ticketry on your Mac are different versions. Update Ticketry on the Mac first, then this app.";
    default:
      return error.message;
  }
}

/** How the Mac lists this device in its settings. */
function deviceName(): string {
  const { userAgent } = navigator;
  if (/iPhone/.test(userAgent)) return "iPhone";
  if (isIpad()) return "iPad";
  if (/Android/.test(userAgent)) return "Android phone";
  return "Phone window";
}
