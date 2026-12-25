import { lazy, Suspense } from "react";

import { placeKey, placeTicketId, type NavigationState, type Place } from "../../navigation/navigationStack";
import { DesignShelf } from "../documents/DesignShelf";
import { TicketWork } from "../ticket/TicketWork";
import { BackBar } from "./BackBar";
import { ConversationWork } from "./ConversationWork";
import { ModuleOverview } from "./ModuleOverview";

// The diff viewer loads when a diff is first opened.
const ChangesWork = lazy(() => import("../changes/ChangesWork"));

/**
 * Everything beside the left column: the one ticket, conversation or checkout
 * that is open. Without a state only the open designs stay, out of sight.
 */
export function WorkArea({ state }: { state: NavigationState | null }) {
  return (
    <div className="pane">
      <DesignShelf>
        {state && <BackBar state={state} />}
        {state && <Work place={state.place} />}
      </DesignShelf>
    </div>
  );
}

/** Keyed by what is open, not by its tab, so a ticket's header stays while its tabs change. */
function Work({ place }: { place: Place }) {
  switch (place.screen) {
    case "ticket":
    case "agent":
      return <TicketWork key={placeTicketId(place)} place={place} />;
    case "conversation":
      return <ConversationWork key={placeKey(place)} runId={place.runId} />;
    case "changes":
      return (
        <Suspense fallback={null}>
          <ChangesWork place={place} />
        </Suspense>
      );
    case "now":
      return (
        <main className="screen out" tabIndex={-1}>
          <p className="centered">Nothing needs you.</p>
        </main>
      );
    default:
      return <ModuleOverview />;
  }
}
