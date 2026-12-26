import { usePhoneData, type PhoneTicket, type StartOptions, type StartPick } from "../../../data/phoneData";
import { placeTicketId } from "../../../navigation/navigationStack";
import { agentName } from "../../../parts/agentName";
import { isPendingRun } from "../../../parts/pendingStarts";
import { usePhoneShell } from "../../../parts/phoneShellContext";
import { TicketKey } from "../../../parts/TicketRow";
import { Sheet } from "../../../sheets/Sheet";
import { usePadData } from "../../data/padData";
import type { StartChoices } from "../../data/ticket/ticketData";
import { useTextDraft } from "../../editor/useTextDraft";
import { usePadShell } from "../../shell/padShellContext";
import { usePanelState } from "../../usePanelState";
import { noteDraftKey } from "../draftKeys";
import { resolvedAgent, StartAgentChoice, USUAL_AGENT } from "./StartAgentChoice";
import { chosenMode, offeredModes, type StartMode } from "./startModes";

const NOTE_LIMIT = 8_000;

const listOf = (names: readonly string[]) =>
  [names.slice(0, -1).join(", "), names.at(-1)].filter(Boolean).join(" and ");

/** Starts an agent on a ticket, or another chat beside the ones it has, with the Mac's choices. */
export function StartPanel({ ticket, firstMode }: { ticket: PhoneTicket; firstMode?: StartMode }) {
  const options = usePhoneData().startOptions(ticket.id);
  const choices = usePadData().ticket.useStartChoices(ticket.id);
  const { board, closeSheet } = usePhoneShell();
  const run = board.runByTicket.get(ticket.id);
  const hasAgent = !!run && run.label !== "failed";
  const blocked = run && isPendingRun(run) ? "An agent is starting on this ticket." : choices.blocked;
  return (
    <Sheet label={`Start ${ticket.key}`} className="start-panel">
      <small className="mut"><TicketKey ticket={ticket} /></small>
      <h2 className="sheet-title">{hasAgent ? "Start another chat" : ticket.name}</h2>
      {blocked ? (
        <>
          <p className="warn">{blocked}</p>
          <button type="button" className="btn sec" onClick={closeSheet}>Close</button>
        </>
      ) : (
        <StartForm {...{ ticket, options, choices, hasAgent, firstMode }} />
      )}
    </Sheet>
  );
}

function StartForm({
  ticket,
  options,
  choices,
  hasAgent,
  firstMode,
}: {
  ticket: PhoneTicket;
  options: StartOptions;
  choices: StartChoices;
  hasAgent: boolean;
  firstMode?: StartMode;
}) {
  const { board, locked, start, startGroup, closeSheet } = usePhoneShell();
  const { place, showTab } = usePadShell();
  const [wantedMode, setMode] = usePanelState<StartMode | null>("start-mode", firstMode ?? null);
  const [pick, setPick] = usePanelState("start-agent", USUAL_AGENT);
  const [draft, setDraft, settle] = useTextDraft(noteDraftKey(ticket.id));
  const note = draft?.text ?? "";
  const run = board.runByTicket.get(ticket.id);
  const offered = offeredModes({
    options, choices, hasAgent, stateName: board.stateById.get(ticket.stateId)?.name ?? "its state",
  });
  const mode = chosenMode(offered, wantedMode);
  const { agent, usesSaved, model, effort } = resolvedAgent(options, choices.models, pick);
  const picksAgent = mode === "stage" || mode === "chat";
  const startsWith = usesSaved ? options.savedModel : model?.name ?? agentName(agent);
  const isTooLong = picksAgent && note.trim().length > NOTE_LIMIT;

  const go = () => {
    if (locked || isTooLong) return;
    if (mode === "group") {
      closeSheet();
      startGroup(ticket, options.group?.count ?? 0);
      return;
    }
    const startPick: StartPick = {
      model: model
        ? { provider: model.provider, model: model.model, ...(effort && { reasoning: effort.id }) }
        : null,
      justChat: mode === "chat",
      note: note.trim() || null,
    };
    start(mode === "build"
      ? { ticket, agent, how: "build" }
      : {
          ticket,
          agent,
          how: usesSaved ? "own" : "start",
          pick: startPick,
          whenTaken: () => void settle({ sent: note }),
        });
    // Its chat says by itself that an agent is on its way.
    if (placeTicketId(place) === ticket.id) showTab({ screen: "agent", ticketId: ticket.id });
    else closeSheet();
  };

  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        go();
      }}
    >
      {hasAgent && run && (
        <p className="warn">
          {agentName(run.agent)} is on this ticket{run.otherMac ? `, on ${run.otherMac}` : ""}. Both will
          work on the same files.
        </p>
      )}
      {options.waitingFor.length > 0 && (
        <p className="warn">
          {listOf(options.waitingFor.map(({ key }) => key))} should finish first. You can still start this.
        </p>
      )}
      <div role="group" aria-label="What to start">
        {offered.map(({ mode: one, name, hint, blocked }) => (
          <button
            key={one}
            type="button"
            className="opt"
            aria-pressed={mode === one}
            disabled={blocked !== null}
            onClick={() => setMode(one)}
          >
            <span>
              <b>{name}</b>
              <small>{blocked ?? hint}</small>
            </span>
          </button>
        ))}
      </div>
      {picksAgent ? (
        <>
          <StartAgentChoice options={options} models={choices.models} pick={pick} onPick={setPick} />
          <label className="field">
            <span>{mode === "chat" ? "Your message" : "Add something for the agent"} (optional)</span>
            <textarea
              rows={3}
              value={note}
              onChange={(event) =>
                setDraft(event.target.value
                  ? { text: event.target.value, startedFrom: "", version: null }
                  : null)}
            />
          </label>
          {isTooLong && <p className="problem">This is too long. Keep it under {NOTE_LIMIT} characters.</p>}
        </>
      ) : (
        <p className="mut agents">
          Uses the agent set for {mode === "build" ? options.buildNow?.targetState : "each ticket"}
        </p>
      )}
      <button type="submit" className="btn" disabled={locked || isTooLong}>
        {mode === "build" ? "Move and start" : mode === "group" ? "Start 1 agent" : `Start ${startsWith}`}
      </button>
    </form>
  );
}
