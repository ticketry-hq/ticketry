import { useRef, type KeyboardEvent } from "react";

export interface SegmentedOption<T extends string> {
  readonly value: T;
  readonly label: string;
}

interface SegmentedControlProps<T extends string> {
  /** Accessible name of the group. */
  readonly label: string;
  readonly options: readonly SegmentedOption<T>[];
  readonly value: T;
  readonly onChange: (value: T) => void;
  readonly disabled?: boolean;
  /**
   * Taking no input for now (a save in flight). Unlike `disabled`, the chosen
   * segment keeps the keyboard: a key that started the save does not lose focus.
   */
  readonly busy?: boolean;
  /** Ids of visible text that describes the choice (a note, an error). */
  readonly describedBy?: string;
  readonly size?: "compact" | "regular";
}

const NEXT_KEYS = new Set(["ArrowRight", "ArrowDown"]);
const PREVIOUS_KEYS = new Set(["ArrowLeft", "ArrowUp"]);

/**
 * A row of mutually exclusive choices: a radio group drawn as joined
 * segments. Tab reaches the chosen segment only; arrow keys, Home and End
 * move the choice, as native radio buttons do.
 */
export function SegmentedControl<T extends string>({
  label,
  options,
  value,
  onChange,
  disabled = false,
  busy = false,
  describedBy,
  size = "regular",
}: SegmentedControlProps<T>) {
  const buttons = useRef<Array<HTMLButtonElement | null>>([]);
  const selectedIndex = Math.max(0, options.findIndex((option) => option.value === value));

  const inert = disabled || busy;

  function choose(index: number): void {
    if (inert) return;
    const option = options[index];
    if (!option) return;
    buttons.current[index]?.focus();
    if (option.value !== value) onChange(option.value);
  }

  function handleKeyDown(event: KeyboardEvent<HTMLDivElement>): void {
    if (inert) return;
    const last = options.length - 1;
    let next: number | null = null;
    if (NEXT_KEYS.has(event.key)) next = selectedIndex === last ? 0 : selectedIndex + 1;
    else if (PREVIOUS_KEYS.has(event.key)) next = selectedIndex === 0 ? last : selectedIndex - 1;
    else if (event.key === "Home") next = 0;
    else if (event.key === "End") next = last;
    if (next === null) return;
    event.preventDefault();
    event.stopPropagation();
    choose(next);
  }

  const padding = size === "compact" ? "px-1.5 text-xs" : "px-3 py-1 text-sm";
  return (
    <div
      role="radiogroup"
      aria-label={label}
      aria-disabled={inert || undefined}
      aria-busy={busy || undefined}
      aria-describedby={describedBy}
      onKeyDown={handleKeyDown}
      className="inline-flex shrink-0 border border-pane-border"
    >
      {options.map((option, index) => {
        const checked = index === selectedIndex;
        return (
          <button
            key={option.value}
            ref={(element) => {
              buttons.current[index] = element;
            }}
            type="button"
            role="radio"
            aria-checked={checked}
            tabIndex={checked ? 0 : -1}
            disabled={disabled}
            aria-disabled={busy || undefined}
            onClick={() => choose(index)}
            className={`${padding} whitespace-nowrap outline-none focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-focus-accent disabled:cursor-not-allowed disabled:opacity-50 aria-disabled:cursor-not-allowed aria-disabled:opacity-50 ${
              index > 0 ? "border-l border-pane-border" : ""
            } ${
              checked
                ? "bg-pane-title font-semibold text-focus-accent"
                : inert
                  ? "text-text-secondary"
                  : "text-text-secondary hover:bg-pane-title hover:text-text-primary"
            }`}
          >
            {option.label}
          </button>
        );
      })}
    </div>
  );
}
