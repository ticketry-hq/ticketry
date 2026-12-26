import { useRef, useSyncExternalStore } from "react";

import { usePhoneData } from "../data/phoneData";
import { agentName } from "../parts/agentName";
import { usePhoneShell } from "../parts/phoneShellContext";
import { EMPTY_CONVERSATION, type ConversationDraft } from "../parts/unsentText";
import { isRequestFor, requestFor } from "./conversationRequest";
import { draftModule } from "./draftModule";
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

  const moduleId = draftModule(board, { words: draft.text, moduleId: draft.moduleId, inView: moduleInView });
  const options = moduleId ? data.conversationOptions(moduleId) : null;
  // One turned off on the Mac since it was chosen falls back to the default. One already
  // asked for stays: its answer may only be lost, and Default would start a second agent.
  const isOn = !!draft.agent && !!options?.agents.includes(draft.agent);
  const askedWhileOn = !!draft.agent && !isOn && isRequestFor(draft.request, { ...draft, moduleId });
  const agent = isOn || askedWhileOn ? draft.agent : null;
  // Its module is gone, and nobody can see here whether it began.
  const askedInGone = !moduleId && isRequestFor(draft.request, draft);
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
          // The words are for the module they were written under, wherever the sheet opens next.
          onChange={(event) => edit({ text: event.target.value, moduleId: moduleId ?? draft.moduleId })}
        />
        <ModuleChoice chosen={moduleId} busy={busy} onChoose={(id) => edit({ moduleId: id })} />
        {askedInGone && (
          <p className="warn">
            An agent may already have started there. Look on your Mac before you start another.
          </p>
        )}
        {options?.blocked && <p className="warn">{options.blocked}</p>}
        {options && !options.blocked && (
          <div className="agents three" role="group" aria-label="Agent">
            {[null, ...options.agents, ...(askedWhileOn ? [agent] : [])].map((option) => (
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
        {askedWhileOn && !options?.blocked && (
          <p className="warn">
            {agentName(draft.agent!)} is turned off on your Mac now. This asks for the same start again. Pick
            another agent for a new one.
          </p>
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
