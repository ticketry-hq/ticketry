import { Fragment, useEffect, useId, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import { IconChevronDown } from "../../../shared/ui/icons";
import { nameChatDevices, type ChatDeviceChoices } from "../../agent-chat/server-mode/useChatDeviceChoices";
import { boardRunDestinationLabel, type BoardRunChoice, type BoardRunDestination } from "../../board-sharing/boardRunDestinations";
import type { ChosenRunHost } from "../terminal";

export const CHOOSE_WHERE_TO_RUN = "Choose where to run";

interface MenuItem {
  key: string;
  host?: ChosenRunHost;
  destination?: BoardRunDestination;
  text: string;
  unavailable: string | null;
  /** A reason that asks only for a wait reads muted, not as a fix. */
  waiting?: boolean;
  isDefault: boolean;
  environmentId?: string;
}

function choices(defaultHost: ChosenRunHost | null, chatNote: string | null, addingChat?: boolean, devices?: ChatDeviceChoices): MenuItem[] {
  const chat = addingChat ? "Add chat" : "Run in chat";
  const named = devices && nameChatDevices(devices);
  const chatItems: MenuItem[] = named
    ? devices.options.map((device) => ({
        key: device.key,
        host: "t3_thread",
        text: `${chat} · ${device.label}`,
        unavailable: device.unavailable,
        isDefault: device.isDefault && defaultHost === "t3_thread",
        environmentId: device.environmentId ?? undefined,
      }))
    : [{
        key: "chat",
        host: "t3_thread",
        text: chat,
        unavailable: chatNote,
        isDefault: defaultHost === "t3_thread",
      }];
  return [{ key: "terminal", host: "terminal", text: "Run in terminal", unavailable: null, isDefault: defaultHost === "terminal" }, ...chatItems];
}

const FOCUS_RING =
  "outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-focus-accent";

export interface RunHostMenuProps {
  /** The stored default, marked '(default)'; null while unknown. */
  readonly defaultHost: ChosenRunHost | null;
  /** Why 'Run in chat' cannot be chosen now; null when it can. */
  readonly chatNote: string | null;
  readonly addingChat?: boolean;
  readonly chatDevices?: ChatDeviceChoices;
  readonly offerChat?: boolean;
  /** Every other Board Mac; one that cannot take this run is listed with its reason. */
  readonly boardDestinations?: readonly BoardRunChoice[];
  readonly onChooseBoard?: (destination: BoardRunDestination) => void;
  /** The menu opened: the owner may read the Board facts again. */
  readonly onOpen?: () => void;
  /** Launches with the chosen host; the menu does not launch. */
  readonly onChoose: (host: ChosenRunHost, chatEnvironmentId?: string) => void;
  /** A launch is in flight: the caret is held and the menu closed. */
  readonly pending: boolean;
  /** The main action's name ('Run item', 'Run now'), for the menu's name. */
  readonly label: string;
  /**
   * The caret or menu held focus as the whole menu went away (the chat host
   * stopped being offered); the owner puts focus somewhere that stays.
   */
  readonly onFocusLost?: () => void;
}

/**
 * The split button's caret and its two-item host menu (S6, D-22). Alt+Down,
 * Down or a press opens it on the first item; Up opens it on the last.
 * Arrows, Home and End move; Enter or Space chooses; Escape and Tab close it
 * and return focus to the caret; a press outside closes it. Focus follows
 * the pointer over the items, so only one row is ever lit.
 */
export function RunHostMenu({
  defaultHost,
  chatNote,
  addingChat,
  chatDevices,
  offerChat = true,
  boardDestinations = [],
  onChooseBoard,
  onOpen,
  onChoose,
  pending,
  label,
  onFocusLost,
}: RunHostMenuProps) {
  const [open, setOpen] = useState(false);
  const containerRef = useRef<HTMLDivElement>(null);
  const caretRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const focusAtRef = useRef<"first" | "last">("first");
  const menuId = useId();
  const noteId = useId();
  const locals = choices(defaultHost, chatNote, addingChat, chatDevices);
  const options = [
    ...(offerChat ? locals : locals.filter((option) => option.host === "terminal")),
    ...boardDestinations.map(({ availability, ...destination }): MenuItem => ({
      key: `board:${destination.macId}`,
      text: `Run on ${boardRunDestinationLabel(destination)}`,
      destination,
      unavailable: availability.kind === "blocked" ? availability.reason : null,
      waiting: availability.kind === "blocked" && availability.tone === "checking",
      isDefault: false,
    })),
  ];
  const firstBoardIndex = options.findIndex((option) => option.destination);
  const optionKeys = options.map((option) => option.key).join("|");
  const previousOptionKeys = useRef(optionKeys);

  const onFocusLostRef = useRef(onFocusLost);
  onFocusLostRef.current = onFocusLost;

  useEffect(() => {
    if (!pending) return;
    // A launch started elsewhere (the shortcut, another surface): the menu
    // closes, and focus inside it goes back to the caret, not the page body.
    if (menuRef.current?.contains(document.activeElement)) caretRef.current?.focus();
    setOpen(false);
  }, [pending]);

  // Runs before React removes the menu's nodes, while focus is still inside.
  useLayoutEffect(() => () => {
    if (containerRef.current?.contains(document.activeElement)) onFocusLostRef.current?.();
  }, []);

  useLayoutEffect(() => {
    const optionsChanged = previousOptionKeys.current !== optionKeys;
    previousOptionKeys.current = optionKeys;
    if (open && optionsChanged && document.activeElement === document.body) {
      setOpen(false);
      caretRef.current?.focus();
    }
  }, [open, optionKeys]);

  useEffect(() => {
    if (!open) return;
    const items = menuItems(menuRef.current);
    (focusAtRef.current === "last" ? items[items.length - 1] : items[0])?.focus();
    const dismissOutside = (event: MouseEvent) => {
      if (!containerRef.current?.contains(event.target as Node)) setOpen(false);
    };
    document.addEventListener("mousedown", dismissOutside);
    return () => document.removeEventListener("mousedown", dismissOutside);
  }, [open]);

  const close = () => {
    setOpen(false);
    caretRef.current?.focus();
  };
  const openAt = (at: "first" | "last") => {
    if (pending) return;
    focusAtRef.current = at;
    setOpen(true);
    onOpen?.();
  };
  const choose = (item: MenuItem) => {
    if (item.unavailable) return;
    close();
    if (item.destination) {
      onChooseBoard?.(item.destination);
    } else if (item.host && item.environmentId) {
      onChoose(item.host, item.environmentId);
    } else if (item.host) {
      onChoose(item.host);
    }
  };

  const onCaretKeyDown = (event: KeyboardEvent<HTMLButtonElement>) => {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      openAt("first");
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      openAt("last");
    }
  };

  const onMenuKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const items = menuItems(menuRef.current);
    const current = items.indexOf(document.activeElement as HTMLButtonElement);
    const move = (index: number) => {
      event.preventDefault();
      items[(index + items.length) % items.length]?.focus();
    };
    switch (event.key) {
      case "Escape":
      case "Tab":
        event.preventDefault();
        event.stopPropagation();
        close();
        return;
      case "ArrowDown":
        return move(current + 1);
      case "ArrowUp":
        return move(current - 1);
      case "Home":
        return move(0);
      case "End":
        return move(items.length - 1);
      case "Enter":
      case " ": {
        event.preventDefault();
        const option = options[current];
        if (option) choose(option);
        return;
      }
      default:
    }
  };

  return (
    <div ref={containerRef} data-run-host-menu="" className="relative flex h-full">
      <button
        ref={caretRef}
        type="button"
        aria-label={CHOOSE_WHERE_TO_RUN}
        title={CHOOSE_WHERE_TO_RUN}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={open ? menuId : undefined}
        aria-disabled={pending || undefined}
        onClick={() => (open ? close() : openAt("first"))}
        onKeyDown={onCaretKeyDown}
        className={`inline-flex h-full items-center px-1.5 text-text-secondary hover:bg-pane-title hover:text-text-primary active:bg-pane-border aria-expanded:bg-pane-border aria-disabled:cursor-wait aria-disabled:opacity-60 aria-disabled:hover:bg-transparent ${FOCUS_RING}`}
      >
        <IconChevronDown size={12} />
      </button>
      {open ? (
        <div
          ref={menuRef}
          id={menuId}
          role="menu"
          aria-label={`${label}: where to run`}
          onKeyDown={onMenuKeyDown}
          className="absolute left-0 top-full z-20 mt-1 min-w-[190px] max-w-[320px] border border-pane-border bg-pane-panel py-1 shadow-lg"
        >
          {options.map((item, index) => {
            const { host, text, unavailable, isDefault } = item;
            const name = isDefault ? `${text} (default)` : text;
            const descriptionId = `${noteId}-${index}`;
            return (
              <Fragment key={item.key}>
              {index === firstBoardIndex && index > 0 ? (
                <div role="separator" className="my-1 border-t border-pane-border" />
              ) : null}
              <button
                type="button"
                role="menuitem"
                tabIndex={-1}
                data-run-host={host}
                data-run-board-mac={item.destination?.macId}
                aria-label={name}
                aria-disabled={unavailable ? true : undefined}
                aria-describedby={unavailable ? descriptionId : undefined}
                onClick={() => choose(item)}
                onPointerMove={(event) => {
                  if (document.activeElement !== event.currentTarget) event.currentTarget.focus();
                }}
                className={`block w-full px-3 py-1.5 text-left text-sm focus:bg-pane-title ${FOCUS_RING} ${
                  unavailable
                    ? "cursor-not-allowed text-text-muted"
                    : "text-text-primary hover:bg-pane-title active:bg-pane-border"
                }`}
              >
                {text}
                {isDefault ? <span className="text-text-muted"> (default)</span> : null}
                {unavailable ? (
                  <span
                    id={descriptionId}
                    className={`block whitespace-normal text-xs ${item.waiting ? "text-text-muted" : "text-lifecycle-attention"}`}
                  >
                    {unavailable}
                  </span>
                ) : null}
              </button>
              </Fragment>
            );
          })}
        </div>
      ) : null}
    </div>
  );
}

function menuItems(menu: HTMLDivElement | null): HTMLButtonElement[] {
  return Array.from(menu?.querySelectorAll<HTMLButtonElement>("[role=menuitem]") ?? []);
}
