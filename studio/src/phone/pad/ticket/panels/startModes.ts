import type { StartOptions } from "../../../data/phoneData";
import type { StartChoices } from "../../data/ticket/ticketData";

/** `stage` does its state's own work; `chat` only talks; `build` moves it on first; `group` runs its sub-tickets. */
export type StartMode = "stage" | "chat" | "build" | "group";

export interface OfferedMode {
  readonly mode: StartMode;
  readonly name: string;
  readonly hint: string;
  /** Null when it can be chosen; otherwise why not. */
  readonly blocked: string | null;
}

/** The ways an agent can start, the usual one first. Beside a live agent there is only another chat. */
export function offeredModes({
  options,
  choices,
  stateName,
  hasAgent,
}: {
  options: StartOptions;
  choices: StartChoices;
  stateName: string;
  hasAgent: boolean;
}): readonly OfferedMode[] {
  const stage: OfferedMode = {
    mode: "stage",
    name: options.buildNow ? "Explore the idea" : `Run ${stateName}`,
    hint: `Does what ${stateName} asks for. The ticket stays there`,
    blocked: choices.stageBlocked,
  };
  const chat: OfferedMode = {
    mode: "chat",
    name: "Just chat",
    hint: "Knows the ticket and does only what you say",
    blocked: null,
  };
  if (hasAgent) return [stage, chat];
  const { group, buildNow } = options;
  return [
    ...(group ? [{
      mode: "group" as const,
      name: group.count === 1 ? "Run its sub-ticket" : `Run ${group.count} sub-tickets one at a time`,
      hint: "Next starts after the last reaches Review",
      blocked: null,
    }] : []),
    stage,
    ...(buildNow ? [{
      mode: "build" as const,
      name: "Build it now",
      hint: `Moves to ${buildNow.targetState}`,
      blocked: null,
    }] : []),
    chat,
  ];
}

/** What is chosen when nobody chose yet, or when the choice went away under the open sheet. */
export function chosenMode(offered: readonly OfferedMode[], wanted: StartMode | null): StartMode {
  const possible = offered.filter(({ blocked }) => blocked === null);
  return (possible.find(({ mode }) => mode === wanted) ?? possible[0])?.mode ?? "chat";
}
