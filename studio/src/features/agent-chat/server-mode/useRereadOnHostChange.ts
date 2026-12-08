import { useEffect, useRef } from "react";
import { useChatHostStatus } from "../chatHostStatus";
import { loadChatServer } from "./chatServerStore";

/**
 * Reads the chat server again whenever the host's status changes state or
 * reason, so "T3 Code is not running" clears by itself on the health
 * cadence, and a new sign-in shows Connected once the host accepts it.
 */
export function useRereadOnHostChange(): void {
  const host = useChatHostStatus();
  const key = `${host.state}:${host.reason ?? ""}`;
  const last = useRef(key);
  useEffect(() => {
    if (last.current === key) return;
    last.current = key;
    void loadChatServer();
  }, [key]);
}
