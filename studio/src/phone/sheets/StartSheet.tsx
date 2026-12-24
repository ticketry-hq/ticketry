import { useState } from "react";

import { usePhoneData, type PhoneTicket, type StartOptions } from "../data/phoneData";
import { isPendingRun } from "../parts/pendingStarts";
import { usePhoneShell } from "../parts/phoneShellContext";
import { TicketKey } from "../parts/TicketRow";
import { agentName } from "../parts/agentName";
import { Sheet } from "./Sheet";

type Mode = "one" | "build" | "group";

/** `A`, `A and B`, `A, B and C`. */
const listOf = (names: readonly string[]) =>
  [names.slice(0, -1).join(", "), names.at(-1)].filter(Boolean).join(" and ");

function firstMode(options: StartOptions): Mode {
  return options.group ? "group" : "one";
}

export function StartSheet({ ticket }: { ticket: PhoneTicket }) {
  const data = usePhoneData();
  const { board, closeSheet } = usePhoneShell();
  const options = data.startOptions(ticket.id);
  const run = board.runByTicket.get(ticket.id);
  // Only this phone knows of a start the Mac has not turned into a run yet.
  const blocked =
    run && isPendingRun(run) ? "An agent is starting on this ticket." : options.blocked;
  const module = ticket.moduleId ? board.moduleById.get(ticket.moduleId) : undefined;
  return (
    <Sheet label={`Start ${ticket.key}`}>
      <small className="mut">
        <TicketKey ticket={ticket} />
        {module && ` · ${module.name}`}
      </small>
      <h2 className="sheet-title">{ticket.name}</h2>
      {blocked ? (
        <>
          <p className="warn">{blocked}</p>
          <button type="button" className="btn sec" onClick={closeSheet}>
            Close
          </button>
        </>
      ) : (
        <StartChoices ticket={ticket} options={options} />
      )}
    </Sheet>
  );
}

function StartChoices({ ticket, options }: { ticket: PhoneTicket; options: StartOptions }) {
  const { board, locked, start, startGroup, closeSheet } = usePhoneShell();
  const [chosenMode, setMode] = useState<Mode | null>(null);
  const [chosenAgent, setAgent] = useState<"claude" | "codex" | null>(null);
  // The board can change under an open sheet; a choice that is gone falls back.
  const offered = { one: true, build: !!options.buildNow, group: !!options.group };
  const mode = chosenMode && offered[chosenMode] ? chosenMode : firstMode(options);
  const agent =
    chosenAgent && options.agents.includes(chosenAgent) ? chosenAgent : options.suggestedAgent;
  const savedModel = chosenAgent ? null : options.savedModel;
  const stateName = board.stateById.get(ticket.stateId)?.name ?? "its state";
  const count = options.group?.count ?? 0;

  const go = () => {
    closeSheet();
    if (mode === "group") startGroup(ticket, count);
    else start({ ticket, agent, how: mode === "build" ? "build" : savedModel ? "own" : "start" });
  };

  return (
    <>
      {options.waitingFor.length > 0 && (
        <p className="warn">
          {listOf(options.waitingFor.map((blocker) => blocker.key))} should finish first. You
          can still start this.
        </p>
      )}
      {options.group && (
        <Choice
          name={count === 1 ? "Run its sub-ticket" : `Run ${count} one at a time`}
          hint="Next starts after the last reaches Review"
          chosen={mode === "group"}
          onChoose={() => setMode("group")}
        />
      )}
      {options.buildNow || options.group ? (
        <Choice
          name={options.group ? "Only this ticket" : "Explore the idea"}
          hint={`Stays in ${stateName}`}
          chosen={mode === "one"}
          onChoose={() => setMode("one")}
        />
      ) : (
        <p className="mut stays">Stays in {stateName}</p>
      )}
      {options.buildNow && (
        <Choice
          name="Build it now"
          hint={`Moves to ${options.buildNow.targetState}`}
          chosen={mode === "build"}
          onChoose={() => setMode("build")}
        />
      )}
      {mode === "one" ? (
        <div className="two agents">
          {options.savedModel && (
            <button
              type="button"
              className="opt saved"
              aria-pressed={savedModel !== null}
              onClick={() => setAgent(null)}
            >
              {options.savedModel}
              <small className="mut">Saved for this ticket</small>
            </button>
          )}
          {options.agents.map((name) => (
            <button
              key={name}
              type="button"
              className="opt"
              aria-pressed={!savedModel && agent === name}
              onClick={() => setAgent(name)}
            >
              {agentName(name)}
            </button>
          ))}
        </div>
      ) : (
        <p className="mut agents">
          Uses the agent set for {mode === "build" ? options.buildNow?.targetState : "each ticket"}
        </p>
      )}
      <button type="button" className="btn" disabled={locked} onClick={go}>
        {mode === "build"
          ? "Move and start"
          : mode === "group"
            ? "Start 1 agent"
            : `Start ${savedModel ?? agentName(agent)}`}
      </button>
    </>
  );
}

function Choice({
  name,
  hint,
  chosen,
  onChoose,
}: {
  name: string;
  hint: string;
  chosen: boolean;
  onChoose: () => void;
}) {
  return (
    <button type="button" className="opt" aria-pressed={chosen} onClick={onChoose}>
      <span>
        <b>{name}</b>
        <small>{hint}</small>
      </span>
    </button>
  );
}
