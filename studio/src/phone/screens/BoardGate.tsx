import { useEffect, useState } from "react";

import { usePhoneData } from "../data/phoneData";

/** A quick load should not flash a message. */
const QUIET_MS = 400;

export function BoardLoading() {
  const { macName } = usePhoneData();
  const [slow, setSlow] = useState(false);
  useEffect(() => {
    const timer = setTimeout(() => setSlow(true), QUIET_MS);
    return () => clearTimeout(timer);
  }, []);
  return (
    <div className="phone">
      <main className="screen gate" role="status">
        {slow && <p className="centered">Loading tickets from {macName}…</p>}
      </main>
    </div>
  );
}

export function BoardFailed({
  message,
  onDisconnect,
}: {
  message: string;
  onDisconnect: () => Promise<void>;
}) {
  const { retry } = usePhoneData();
  return (
    <div className="phone">
      <main className="screen gate">
        <h1 className="name">Your tickets did not load</h1>
        <p className="p">{message}</p>
        <button type="button" className="btn" onClick={retry}>
          Try again
        </button>
        <Disconnect onDisconnect={onDisconnect} />
      </main>
    </div>
  );
}

export function NeedsUpdate({ onDisconnect }: { onDisconnect: () => Promise<void> }) {
  const { macName, retry } = usePhoneData();
  return (
    <div className="phone">
      <main className="screen gate">
        <h1 className="name">Update needed</h1>
        <p className="p">
          This app and Ticketry on {macName} are different versions. Update Ticketry on {macName}{" "}
          first. If it is already up to date, update this app.
        </p>
        <button type="button" className="btn" onClick={retry}>
          Try again
        </button>
        <Disconnect onDisconnect={onDisconnect} />
      </main>
    </div>
  );
}

function Disconnect({ onDisconnect }: { onDisconnect: () => Promise<void> }) {
  return (
    <button type="button" className="btn sec" onClick={() => void onDisconnect()}>
      Connect another Mac
    </button>
  );
}
