import { ConversationIcon, IdeaIcon, PlusIcon, SearchIcon } from "../parts/icons";
import { usePhoneShell } from "../parts/phoneShellContext";

/** The one button over home's list. */
export function AddButton() {
  const { showSheet } = usePhoneShell();
  return (
    <button
      type="button"
      className="fab"
      aria-label="Add or search"
      onClick={() => showSheet({ kind: "add" })}
    >
      <PlusIcon />
    </button>
  );
}

/**
 * Its menu. The screen behind, button included, is inert while this is open,
 * so the menu draws its own + in the same spot, turned into a close button.
 */
export function AddMenu() {
  const { locked, open, showSheet, dismissSheet } = usePhoneShell();
  return (
    <>
      <button type="button" className="shade" aria-label="Close" tabIndex={-1} onClick={dismissSheet} />
      <div className="menu">
        <button type="button" onClick={() => open({ screen: "search" })}>
          <SearchIcon />
          Search tickets
        </button>
        <button type="button" disabled={locked} onClick={() => showSheet({ kind: "conversation" })}>
          <ConversationIcon />
          <span>
            New conversation
            {locked && <small> needs your Mac</small>}
          </span>
        </button>
        <button type="button" disabled={locked} onClick={() => showSheet({ kind: "idea" })}>
          <IdeaIcon />
          <span>
            New idea
            {locked && <small> needs your Mac</small>}
          </span>
        </button>
      </div>
      <button type="button" className="fab turned" aria-label="Close" autoFocus onClick={dismissSheet}>
        <PlusIcon />
      </button>
    </>
  );
}
