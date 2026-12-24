import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
} from "react";
import { createPortal } from "react-dom";
import { prefetchProviderCatalog } from "../../workflows";
import { loadSelectedTicketTerminal } from "../terminals/selectedTicketTerminalLoader";

import type { ScratchLaunchMode, ScratchLaunchContext } from "../types";

const SCRATCH_LAUNCH_MODES: { id: ScratchLaunchMode; label: string }[] = [
  { id: "plan", label: "Plan" },
  { id: "instant", label: "Instant" },
];

/** `＋ Agent` for a scratch workspace. A ticket has the start box instead. */
export function WorkspaceLauncher({
  bucket,
  launchContext,
  triggerRef,
  onScratchLaunchStarted,
}: {
  bucket: string;
  launchContext: ScratchLaunchContext;
  triggerRef: React.RefObject<HTMLButtonElement>;
  /** A committed launch establishes workspace intent before its effects. */
  onScratchLaunchStarted: () => void;
}) {
  const [launchOpen, setLaunchOpen] = useState(false);
  const launchCommittedRef = useRef(false);
  const launchTriggerRef = triggerRef;
  const launchMenuRef = useRef<HTMLDivElement>(null);
  const [launchMenuPosition, setLaunchMenuPosition] = useState<CSSProperties>({});
  const launcherIdentity = bucket;
  const currentLauncherIdentityRef = useRef(launcherIdentity);
  const openLauncherRef = useRef<{
    identity: string;
    context: ScratchLaunchContext;
  } | null>(null);
  currentLauncherIdentityRef.current = launcherIdentity;

  // The launcher menu never survives a workspace-context change: switching
  // bucket or launcher kind must not leave a hidden launch in progress.
  useEffect(() => {
    setLaunchOpen(false);
    launchCommittedRef.current = false;
    openLauncherRef.current = null;
  }, [launcherIdentity]);

  // While open: focus lands on the first menu item, and a pointer press
  // outside the trigger/menu dismisses without consuming the outside action.
  useEffect(() => {
    if (!launchOpen) return;
    launchMenuRef.current
      ?.querySelector<HTMLButtonElement>("[role=menuitem]")
      ?.focus();
    function onPointerDown(event: PointerEvent) {
      const target = event.target as Node;
      if (
        launchMenuRef.current?.contains(target) ||
        launchTriggerRef.current?.contains(target)
      ) {
        return;
      }
      openLauncherRef.current = null;
      setLaunchOpen(false);
    }
    document.addEventListener("pointerdown", onPointerDown);
    return () => document.removeEventListener("pointerdown", onPointerDown);
  }, [launchOpen]);

  useLayoutEffect(() => {
    if (!launchOpen) return;

    const updatePosition = () => {
      const triggerElement = launchTriggerRef.current;
      const trigger = triggerElement?.getBoundingClientRect();
      if (!trigger) return;
      const tabStripBottom =
        triggerElement
          ?.closest<HTMLElement>('[role="tablist"]')
          ?.getBoundingClientRect().bottom ?? trigger.bottom;
      const menu = launchMenuRef.current;
      const viewportGap = 8;
      const menuGap = 4;
      const menuWidth = menu?.offsetWidth ?? 0;
      const menuHeight = menu?.offsetHeight ?? 0;
      const below = Math.max(trigger.bottom, tabStripBottom) + menuGap;
      const fitsBelow = below + menuHeight <= window.innerHeight - viewportGap;

      setLaunchMenuPosition({
        left: Math.max(
          viewportGap,
          Math.min(trigger.left, window.innerWidth - menuWidth - viewportGap),
        ),
        top: fitsBelow
          ? below
          : Math.max(viewportGap, trigger.top - menuHeight - menuGap),
      });
    };

    updatePosition();
    const layoutObserver = typeof ResizeObserver === "undefined"
      ? null
      : new ResizeObserver(updatePosition);
    const trigger = launchTriggerRef.current;
    const menu = launchMenuRef.current;
    const tabStrip = trigger?.closest('[role="tablist"]');
    if (trigger) layoutObserver?.observe(trigger);
    if (menu) layoutObserver?.observe(menu);
    if (tabStrip) layoutObserver?.observe(tabStrip);
    window.addEventListener("resize", updatePosition);
    window.addEventListener("scroll", updatePosition, {
      capture: true,
      passive: true,
    });
    return () => {
      layoutObserver?.disconnect();
      window.removeEventListener("resize", updatePosition);
      window.removeEventListener("scroll", updatePosition, true);
    };
  }, [launchOpen]);

  // Hover and focus are the launcher's intent seam: they start the (large)
  // terminal chunk download, and retry a catalog warm that has not landed yet,
  // before a run is actually started.
  function warmLaunchIntent() {
    void loadSelectedTicketTerminal();
    prefetchProviderCatalog();
  }

  function activateLauncherItem(id: string) {
    if (launchCommittedRef.current) return;
    const opened = openLauncherRef.current;
    if (!opened || opened.identity !== currentLauncherIdentityRef.current) {
      setLaunchOpen(false);
      return;
    }
    launchCommittedRef.current = true;
    openLauncherRef.current = null;
    setLaunchOpen(false);
    onScratchLaunchStarted();
    opened.context.onChooseMode(id as ScratchLaunchMode);
  }

  function onLauncherMenuKeyDown(event: React.KeyboardEvent<HTMLDivElement>) {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      openLauncherRef.current = null;
      setLaunchOpen(false);
      launchTriggerRef.current?.focus();
      return;
    }
    const items = Array.from(
      launchMenuRef.current?.querySelectorAll<HTMLButtonElement>(
        "[role=menuitem]",
      ) ?? [],
    );
    if (items.length === 0) return;
    const current = items.indexOf(document.activeElement as HTMLButtonElement);
    if (
      (event.key === "Enter" || event.key === " ") &&
      current >= 0
    ) {
      event.preventDefault();
      activateLauncherItem(items[current].dataset.launcherItem ?? "");
    } else if (event.key === "ArrowDown") {
      event.preventDefault();
      items[(current + 1) % items.length].focus();
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      items[(current - 1 + items.length) % items.length].focus();
    } else if (event.key === "Home") {
      event.preventDefault();
      items[0].focus();
    } else if (event.key === "End") {
      event.preventDefault();
      items[items.length - 1].focus();
    }
  }

  return (
    <div className="relative shrink-0">
      <button
        type="button"
        ref={launchTriggerRef}
        onClick={() => {
          setLaunchOpen((open) => {
            if (!open) {
              launchCommittedRef.current = false;
              openLauncherRef.current = {
                identity: launcherIdentity,
                context: launchContext,
              };
            } else {
              openLauncherRef.current = null;
            }
            return !open;
          });
        }}
        onPointerEnter={warmLaunchIntent}
        onFocus={warmLaunchIntent}
        aria-haspopup="menu"
        aria-expanded={launchOpen}
        title="Start a new Plan or Instant conversation"
        className="flex shrink-0 items-center border border-dashed border-pane-border px-2 py-0.5 text-xs text-text-muted transition-colors hover:border-focus-accent hover:text-text-primary disabled:cursor-not-allowed disabled:opacity-50 disabled:hover:border-pane-border disabled:hover:text-text-muted"
      >
        ＋ Agent
      </button>
      {launchOpen && createPortal(
        <div
          ref={launchMenuRef}
          role="menu"
          aria-label="Launch agent"
          onKeyDown={onLauncherMenuKeyDown}
          style={launchMenuPosition}
          className="fixed z-50 flex min-w-[10ch] flex-col border border-pane-border bg-pane-panel py-1 shadow-lg"
        >
          {SCRATCH_LAUNCH_MODES.map((item) => (
            <button
              key={item.id}
              type="button"
              role="menuitem"
              data-launcher-item={item.id}
              onClick={() => activateLauncherItem(item.id)}
              className="px-3 py-1 text-left text-xs font-medium text-text-muted hover:bg-pane-title hover:text-text-primary"
            >
              {item.label}
            </button>
          ))}
        </div>,
        document.body,
      )}
    </div>
  );
}
