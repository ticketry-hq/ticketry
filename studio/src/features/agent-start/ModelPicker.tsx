import { useId, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode, type RefObject } from "react";
import type { FavoriteLaunchModel } from "../../runtime/launchOptions";
import { IconCheck } from "../../shared/ui/icons";
import { accountDisplayName, providerDisplayName } from "./modelNames";
import { accountBadge, accountKey, FAVOURITES, isFavorite, openingTab, pickerRows, rowKey } from "./modelPickerRows";
import { ProviderMark, StarIcon } from "./startIcons";
import { accountUsable, modelTitle, type FoundModel, type StartMac } from "./startModel";
import { FOCUS_RING } from "./startStyles";
import { useAnchoredPanel } from "./useAnchoredPanel";

export interface ModelPickerProps {
  readonly mac: StartMac;
  readonly current: FoundModel | null;
  readonly favorites: readonly FavoriteLaunchModel[];
  readonly triggerRef: RefObject<HTMLButtonElement>;
  readonly onChoose: (found: FoundModel) => void;
  readonly onToggleFavorite: (found: FoundModel) => void;
  readonly onClose: () => void;
}

/**
 * Every model one Mac has, by account. The search box keeps focus while the
 * arrows move through the list, as in T3 Code's own picker.
 */
export function ModelPicker({
  mac, current, favorites, triggerRef, onChoose, onToggleFavorite, onClose,
}: ModelPickerProps) {
  const listId = useId();
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);
  // Only the keyboard scrolls the list; a row under the pointer is in view.
  const follow = useRef(true);
  const [tab, setTab] = useState(() => openingTab(mac.accounts, favorites));
  const [search, setSearch] = useState("");
  const { panel, style } = useAnchoredPanel<HTMLDivElement>(true, triggerRef, onClose);
  const rows = pickerRows(mac.accounts, favorites, tab, search);
  const currentKey = current && rowKey(current);
  const [marked, setMarked] = useState(currentKey);
  const at = Math.max(0, rows.findIndex((row) => rowKey(row) === marked));
  const searching = search.trim() !== "";
  const account = mac.accounts.find((option) => accountKey(option) === tab);
  const mixed = searching || tab === FAVOURITES;

  useLayoutEffect(() => input.current?.focus(), []);
  useLayoutEffect(() => {
    if (follow.current) list.current?.querySelector("[data-marked]")?.scrollIntoView?.({ block: "nearest" });
  }, [at, tab, searching]);

  const dismiss = () => {
    onClose();
    triggerRef.current?.focus();
  };
  const choose = (found: FoundModel | undefined) => {
    if (!found) return;
    onChoose(found);
    dismiss();
  };
  const openTab = (next: string) => {
    setTab(next);
    setSearch("");
    follow.current = true;
    setMarked(currentKey);
    input.current?.focus();
  };

  const onSearchKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.nativeEvent.isComposing) return;
    const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
    if (step && rows.length > 0) {
      event.preventDefault();
      follow.current = true;
      setMarked(rowKey(rows[Math.max(0, Math.min(rows.length - 1, at + step))]!));
    } else if (event.key === "Enter") {
      event.preventDefault();
      event.stopPropagation();
      choose(rows[at]);
    }
  };

  const empty = searching ? "No model matches. Clear the search to see them all."
    : tab === FAVOURITES ? "None yet. Star a model to keep it here."
    : account && !accountUsable(account)
      ? `${providerDisplayName(account.provider)} is ${account.enabled ? "signed out" : "switched off"} on ${mac.name}. ${account.enabled ? "Sign in" : "Turn it on"} in T3 Code there to use it.`
    : `No models on ${mac.name}.`;
  const heading = searching ? "All accounts"
    : tab === FAVOURITES ? "Favourites"
    : account ? accountDisplayName(account.provider, account.name) : "";

  return (
    <div
      ref={panel}
      role="dialog"
      data-start-menu="open"
      aria-label="Choose a model"
      style={style}
      onKeyDown={(event) => {
        if (event.key !== "Escape") return;
        event.preventDefault();
        event.stopPropagation();
        dismiss();
      }}
      onBlur={(event) => {
        const next = event.relatedTarget;
        if (next instanceof Node && !event.currentTarget.contains(next) && next !== triggerRef.current) onClose();
      }}
      className="fixed z-50 flex h-[318px] w-[440px] max-w-[calc(100vw-16px)] overflow-hidden border border-pane-border bg-pane-panel text-sm shadow-2xl"
    >
      <div role="group" aria-label="Accounts" className="flex w-12 flex-none flex-col items-center gap-1 overflow-y-auto border-r border-pane-border bg-pane-bg py-1.5">
        <AccountTab label="Favourites" selected={tab === FAVOURITES && !searching} onSelect={() => openTab(FAVOURITES)}>
          <StarIcon filled />
        </AccountTab>
        {mac.accounts.map((option) => {
          const badge = accountBadge(mac.accounts, option);
          const usable = accountUsable(option);
          const why = option.enabled ? "signed out" : "switched off";
          return (
            <AccountTab
              key={accountKey(option)}
              label={`${accountDisplayName(option.provider, option.name)}${usable ? "" : ` (${why})`}`}
              selected={tab === accountKey(option) && !searching}
              onSelect={() => openTab(accountKey(option))}
            >
              <span className={usable ? "" : "opacity-40"}><ProviderMark provider={option.provider} /></span>
              {badge ? (
                <span aria-hidden="true" className="absolute bottom-0.5 right-0.5 min-w-[13px] bg-text-primary text-center text-[9px] font-bold leading-3 text-pane-bg">
                  {badge}
                </span>
              ) : null}
            </AccountTab>
          );
        })}
      </div>
      <div className="flex min-w-0 flex-1 flex-col">
        <input
          ref={input}
          role="combobox"
          aria-label="Search models"
          aria-expanded="true"
          aria-controls={listId}
          aria-autocomplete="list"
          aria-activedescendant={rows.length > 0 ? `${listId}-${at}` : undefined}
          value={search}
          placeholder={`Search models on ${mac.name}`}
          autoComplete="off"
          spellCheck={false}
          onChange={(event) => {
            setSearch(event.target.value);
            setMarked(null);
          }}
          onKeyDown={onSearchKeyDown}
          className="w-full border-b border-pane-border bg-transparent px-3 py-2 text-text-primary outline-none placeholder:text-text-muted focus:border-focus-accent"
        />
        <div ref={list} className="min-h-0 flex-1 overflow-y-auto py-1">
          <div className="px-3 pb-1 pt-1 text-xs text-text-muted">{heading}</div>
          {rows.length === 0 ? <p role="status" className="px-3 py-1 text-text-muted">{empty}</p> : null}
          <div id={listId} role="listbox" aria-label={heading}>
            {rows.map((row, index) => {
              const key = rowKey(row);
              const starred = isFavorite(favorites, row);
              return (
                <div key={key} className={`flex items-center ${index === at ? "bg-pane-title" : ""}`}
                  onPointerMove={() => {
                    if (index === at) return;
                    follow.current = false;
                    setMarked(key);
                  }}>
                  <button
                    type="button"
                    id={`${listId}-${index}`}
                    role="option"
                    tabIndex={-1}
                    aria-selected={key === currentKey}
                    aria-label={modelTitle(row)}
                    data-marked={index === at ? "" : undefined}
                    onClick={() => choose(row)}
                    className="flex h-8 min-w-0 flex-1 items-center gap-2 pl-3 pr-2 text-left text-text-primary outline-none"
                  >
                    <ProviderMark provider={row.account.provider} />
                    <span className={`min-w-0 flex-1 truncate ${key === currentKey ? "font-bold" : ""}`}>{row.model.name}</span>
                    {mixed ? <span className="flex-none text-text-muted">{row.account.name}</span> : null}
                    <span className="w-3 flex-none">{key === currentKey ? <IconCheck size={12} /> : null}</span>
                  </button>
                  <button
                    type="button"
                    tabIndex={-1}
                    aria-pressed={starred}
                    aria-label={`Favourite ${modelTitle(row)}`}
                    title={starred ? "Remove from Favourites" : "Add to Favourites"}
                    onClick={() => {
                      onToggleFavorite(row);
                      input.current?.focus();
                    }}
                    className={`grid h-8 w-8 flex-none place-items-center hover:text-text-primary ${starred ? "text-lifecycle-attention" : "text-text-muted"}`}
                  >
                    <StarIcon filled={starred} />
                  </button>
                </div>
              );
            })}
          </div>
        </div>
      </div>
    </div>
  );
}

function AccountTab({ label, selected, onSelect, children }: {
  label: string; selected: boolean; onSelect: () => void; children: ReactNode;
}) {
  return (
    <button
      type="button"
      aria-label={label}
      aria-pressed={selected}
      title={label}
      onClick={onSelect}
      className={`relative grid h-9 w-9 flex-none place-items-center text-text-secondary hover:bg-pane-title aria-pressed:bg-pane-title aria-pressed:shadow-[inset_2px_0_0] aria-pressed:shadow-focus-accent ${FOCUS_RING}`}
    >
      {children}
    </button>
  );
}
