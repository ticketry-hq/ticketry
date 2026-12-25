import { useRef, useSyncExternalStore } from "react";

import { usePhoneData } from "../data/phoneData";
import { agentName } from "../parts/agentName";
import { usePhoneShell } from "../parts/phoneShellContext";
import { EMPTY_CONVERSATION, type ConversationDraft } from "../parts/unsentText";
import { isRequestFor, requestFor } from "./conversationRequest";
import { ModuleChoice } from "./ModuleChoice";
import { Sheet } from "./Sheet";
import { useSheetAction } from "./useSheetAction";

/** Starts a chat that belongs to a module and to no ticket. */
export function ConversationSheet({ moduleInView }: { moduleInView: string | null }) {
  const data = usePhoneData();
  const { board, locked, unsent, open, say } = usePhoneShell();
  const { conversation: draft } = useSyncExternalStore(unsent.subscribe, unsent.read);
  const { busy, problem, run } = useSheetAction();
  const message = useRef<HTMLTextAreaElement>(null);

  const known = (id: string | null) => (id && board.moduleById.has(id) ? id : null);
  const moduleId = known(draft.moduleId) ?? known(moduleInView) ?? board.modules[0]?.id ?? null;
  const options = moduleId ? data.conversationOptions(moduleId) : null;
  // One turned off on the Mac since it was chosen falls back to the default.
  const agent = draft.agent && options?.agents.includes(draft.agent) ? draft.agent : null;
  const text = draft.text.trim();

  const edit = (change: Partial<ConversationDraft>) =>
    unsent.update(({ conversation }) => ({ conversation: { ...conversation, ...change } }));

  const start = () => {
    if (!moduleId || !text || options?.blocked) return;
    // What is asked is kept with its id: the same sheet opened elsewhere asks the same again.
    const request = requestFor({ ...draft, moduleId, agent });
    edit({ moduleId, agent, request });
    const isStillAsked = () => isRequestFor(request, unsent.read().conversation);
    const answer = data.actions
      .startConversation({ requestId: request.id, moduleId, agent, text })
      .then((result) => {
        if (!result.ok && result.spent && isStillAsked()) edit({ request: null });
        return result;
      });
    void run("New conversation", answer, ({ runId }, stillOpen) => {
      // Changed in a sheet opened again meanwhile, the draft is another conversation.
      if (isStillAsked()) unsent.update(() => ({ conversation: EMPTY_CONVERSATION }));
      const place = { screen: "conversation", runId } as const;
      if (stillOpen) open(place);
      else say("Conversation started", { label: "Open", run: () => open(place) });
    });
  };

  return (
    <Sheet label="New conversation" focusFirst={message}>
      <form
        onSubmit={(event) => {
          event.preventDefault();
          start();
        }}
      >
        <h2 className="sheet-title">New conversation</h2>
        <textarea
          ref={message}
          rows={4}
          aria-label="First message"
          placeholder="What should the agent do?"
          readOnly={busy}
          value={draft.text}
          onChange={(event) => edit({ text: event.target.value })}
        />
        <ModuleChoice chosen={moduleId} busy={busy} onChoose={(id) => edit({ moduleId: id })} />
        {options?.blocked ? (
          <p className="warn">{options.blocked}</p>
        ) : (
          <div className="agents three" role="group" aria-label="Agent">
            {[null, ...(options?.agents ?? [])].map((option) => (
              <button
                key={option ?? "default"}
                type="button"
                className="opt"
                aria-pressed={option === agent}
                disabled={busy}
                onClick={() => edit({ agent: option })}
              >
                {option ? agentName(option) : "Default"}
              </button>
            ))}
          </div>
        )}
        {problem && <p className="problem">{problem}</p>}
        <button
          type="submit"
          className="btn"
          disabled={busy || locked || !text || !options || !!options.blocked}
        >
          {busy ? "Starting…" : problem ? "Try again" : "Start"}
        </button>
      </form>
    </Sheet>
  );
}
