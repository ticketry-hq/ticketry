import { effortDisplayName, modelDisplayName } from "../../../../features/agent-start/modelNames";
import { agentProblem } from "../../../data/board/conversationOptions";
import type { PhoneCatalog } from "../../../data/board/phoneCatalog";
import { stageBinding } from "../../../data/board/stageRules";
import { noAgentFor, ticketProblem } from "../../../data/board/startOptions";
import type { PhoneBoard } from "../../../data/phoneData";
import type { StartChoices } from "./ticketData";

const nothing = (blocked: string): StartChoices => ({ blocked, stageBlocked: null, models: [] });

/**
 * How an agent can start on this ticket. An agent that is already on it is no
 * reason against another chat, and a state without instructions none against
 * just talking.
 */
export function startChoices(
  board: PhoneBoard | null,
  catalog: PhoneCatalog | null,
  ticketId: string,
): StartChoices {
  if (!board || !catalog) return nothing("The board is still loading.");
  const ticket = board.ticketById.get(ticketId);
  if (!ticket) return nothing("This ticket is no longer on the board.");
  return {
    blocked: ticketProblem(board, ticket) ?? agentProblem(catalog),
    stageBlocked: stageBinding(catalog, ticket, ticket.stateId)
      ? null
      : noAgentFor(board.stateById.get(ticket.stateId)?.name),
    models: catalog.models.map(({ provider, model, efforts }) => ({
      provider,
      model,
      name: modelDisplayName(model),
      efforts: efforts.map((id) => ({ id, name: effortDisplayName(id) })),
    })),
  };
}
