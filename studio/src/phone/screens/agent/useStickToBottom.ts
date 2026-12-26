import { useCallback, useLayoutEffect, useRef, useState, type RefObject } from "react";

import { scrollKey, useRemembered } from "../../navigation/screenMemory";

/** Close enough to the end to count as reading the newest output. */
const NEAR_PX = 32;

/** Where a reader who follows along rests: the end, or the top of a card too tall to fit. */
function restingPoint(scroller: HTMLElement): number {
  const end = scroller.scrollHeight - scroller.clientHeight;
  const card = scroller.querySelector<HTMLElement>("[data-request]");
  // The scroller is the card's offset parent.
  return card ? Math.min(end, card.offsetTop - 8) : end;
}

/**
 * Follows new output while the reader is at the end, and never moves them
 * otherwise. `version` changes with every new piece of output.
 */
export function useStickToBottom(
  scroller: RefObject<HTMLElement>,
  content: RefObject<HTMLElement>,
  place: string,
  version: string,
) {
  // Only a reader who left midway has a place worth coming back to.
  const [leftAt, setLeftAt] = useRemembered<number | null>(scrollKey(place), null);
  const following = useRef(true);
  const seen = useRef(version);
  const [hasNew, setHasNew] = useState(false);

  const follow = useCallback(() => {
    const element = scroller.current;
    if (!element || !following.current) return;
    // Only ever downwards: a reader inside a tall card must not be pulled back to its top.
    const target = restingPoint(element);
    if (element.scrollTop < target) element.scrollTop = target;
  }, [scroller]);

  // Runs once per chat. A start that becomes a real run, or a new run after a
  // failed one, is another chat in the same screen, so the reply box keeps focus.
  useLayoutEffect(() => {
    const element = scroller.current;
    if (!element) return;
    following.current = leftAt === null;
    if (leftAt !== null) element.scrollTop = leftAt;
    setHasNew(false);
    return () => setLeftAt(following.current ? null : element.scrollTop);
  }, [scroller, place]);

  useLayoutEffect(() => {
    follow();
    if (!following.current && version !== seen.current) setHasNew(true);
    seen.current = version;
  }, [version, follow]);

  // The reply box growing, the keyboard and a late font all change what fits.
  useLayoutEffect(() => {
    if (!scroller.current || !content.current || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(follow);
    observer.observe(scroller.current);
    observer.observe(content.current);
    return () => observer.disconnect();
  }, [scroller, content, follow]);

  const onScroll = useCallback(() => {
    const element = scroller.current;
    if (!element) return;
    following.current = element.scrollTop >= restingPoint(element) - NEAR_PX;
    if (following.current) setHasNew(false);
  }, [scroller]);

  const jumpToEnd = useCallback(() => {
    following.current = true;
    setHasNew(false);
    follow();
  }, [follow]);

  return { onScroll, hasNew, jumpToEnd };
}
