import { useEffect, useId, useRef, useState, type KeyboardEvent, type ReactNode, type RefObject } from "react";
import { IconCheck, IconChevronDown } from "../../shared/ui/icons";
import { CONTROL, FOCUS_RING } from "./startStyles";
import { useAnchoredPanel } from "./useAnchoredPanel";

export interface StartMenuItem {
  readonly key: string;
  readonly label: string;
  readonly description?: string | null;
  /** The description is something to fix, not just a fact. */
  readonly warns?: boolean;
  readonly icon?: ReactNode;
  readonly checked: boolean;
  readonly disabled?: boolean;
  readonly onChoose: () => void;
}

export interface StartMenuProps {
  /** The menu's heading and name: "Effort", "Run on". */
  readonly title: string;
  /** The button's accessible name, its current value included. */
  readonly label: string;
  readonly items: readonly StartMenuItem[];
  readonly disabled?: boolean;
  readonly quiet?: boolean;
  readonly onOpen?: () => void;
  readonly triggerRef?: RefObject<HTMLButtonElement>;
  readonly children: ReactNode;
}

/**
 * One of the box's choices: a button naming the current value and a menu of
 * the others. Arrows, Home and End move; Enter or Space chooses; Escape and
 * Tab close it and return to the button. Focus follows the pointer, so only
 * one row is ever lit.
 */
export function StartMenu({
  title, label, items, disabled, quiet, onOpen, triggerRef, children,
}: StartMenuProps) {
  const ownRef = useRef<HTMLButtonElement>(null);
  const trigger = triggerRef ?? ownRef;
  const [open, setOpen] = useState(false);
  const menuId = useId();
  const { panel, style } = useAnchoredPanel<HTMLDivElement>(open, trigger, () => setOpen(false));
  const rows = () => Array.from(panel.current?.querySelectorAll<HTMLButtonElement>("[role=menuitemradio]") ?? []);

  useEffect(() => {
    if (disabled) setOpen(false);
  }, [disabled]);

  useEffect(() => {
    if (!open) return;
    const all = rows();
    (all.find((row) => row.getAttribute("aria-checked") === "true") ?? all[0])?.focus();
    // Focus lands once per opening; later answers must not move it.
  }, [open]);

  const show = () => {
    if (disabled) return;
    setOpen(true);
    onOpen?.();
  };
  const close = () => {
    setOpen(false);
    trigger.current?.focus();
  };
  const choose = (item: StartMenuItem) => {
    if (item.disabled) return;
    close();
    item.onChoose();
  };

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const all = rows();
    const at = all.indexOf(document.activeElement as HTMLButtonElement);
    const target = event.key === "ArrowDown" ? at + 1
      : event.key === "ArrowUp" ? at - 1
      : event.key === "Home" ? 0
      : event.key === "End" ? all.length - 1
      : null;
    if (target !== null) {
      event.preventDefault();
      all[(target + all.length) % all.length]?.focus();
    } else if (event.key === "Escape" || event.key === "Tab") {
      event.preventDefault();
      event.stopPropagation();
      close();
    }
  };

  return (
    <>
      <button
        ref={trigger}
        type="button"
        data-start-menu="button"
        aria-label={label}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={open ? menuId : undefined}
        disabled={disabled}
        onClick={() => (open ? close() : show())}
        onKeyDown={(event) => {
          if (open || (event.key !== "ArrowDown" && event.key !== "ArrowUp")) return;
          event.preventDefault();
          show();
        }}
        className={`${CONTROL} ${quiet ? "text-text-secondary" : "text-text-primary"}`}
      >
        {children}
        <IconChevronDown size={12} className="flex-none text-text-muted" />
      </button>
      {open ? (
        <div
          ref={panel}
          id={menuId}
          role="menu"
          data-start-menu="open"
          aria-label={title}
          style={style}
          onKeyDown={onKeyDown}
          className="fixed z-50 w-[340px] max-w-[calc(100vw-16px)] overflow-y-auto border border-pane-border bg-pane-panel py-1 shadow-2xl"
        >
          <div aria-hidden="true" className="px-3 pb-1 pt-1.5 text-xs text-text-muted">{title}</div>
          {items.map((item, index) => (
            <button
              key={item.key}
              type="button"
              role="menuitemradio"
              tabIndex={-1}
              aria-checked={item.checked}
              aria-label={item.label}
              aria-describedby={item.description ? `${menuId}-${index}` : undefined}
              aria-disabled={item.disabled || undefined}
              onClick={() => choose(item)}
              onPointerMove={(event) => {
                if (document.activeElement !== event.currentTarget) event.currentTarget.focus();
              }}
              className={`flex w-full items-center gap-2.5 px-3 py-1.5 text-left text-sm focus:bg-pane-title ${FOCUS_RING} ${
                item.disabled ? "cursor-not-allowed text-text-muted" : "text-text-primary active:bg-pane-border"
              }`}
            >
              {item.icon}
              <span className="min-w-0 flex-1">
                {item.label}
                {item.description ? (
                  <span
                    id={`${menuId}-${index}`}
                    className={`block text-xs ${item.warns ? "text-lifecycle-attention" : "text-text-muted"}`}
                  >
                    {item.description}
                  </span>
                ) : null}
              </span>
              <span className="w-3 flex-none">{item.checked ? <IconCheck size={12} /> : null}</span>
            </button>
          ))}
        </div>
      ) : null}
    </>
  );
}
