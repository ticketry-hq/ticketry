import { useEffect, useRef } from "react";

import { usePhoneData } from "../../data/phoneData";
import type { OutgoingReply } from "../../parts/unsentText";

const FIRST_ASK_MS = 2_000;
/** The Mac may first have to restart its chat server, which can take long. */
const SLOWEST_ASK_MS = 30_000;

/**
 * Asks the Mac what became of these replies, for as long as there are any:
 * soon after the chat opens, the Mac is back or the page is looked at again,
 * then less and less often.
 */
export function useAskAgain(
  replies: readonly OutgoingReply[],
  ask: (reply: OutgoingReply) => Promise<void>,
): void {
  const live = usePhoneData().connection.state === "live";
  const latest = useRef({ replies, ask });
  latest.current = { replies, ask };
  const waiting = replies.map((reply) => reply.requestId).join();

  useEffect(() => {
    if (!live || !waiting) return;
    let round = 0;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const stop = () => {
      round += 1;
      clearTimeout(timer);
    };
    const askIn = (ms: number) => {
      stop();
      const mine = round;
      timer = setTimeout(async () => {
        await Promise.all(latest.current.replies.map(latest.current.ask));
        if (mine === round) askIn(Math.min(ms * 2, SLOWEST_ASK_MS));
      }, ms);
    };
    const onVisibility = () => {
      if (document.visibilityState === "hidden") stop();
      else askIn(FIRST_ASK_MS);
    };
    onVisibility();
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      document.removeEventListener("visibilitychange", onVisibility);
      stop();
    };
  }, [live, waiting]);
}
