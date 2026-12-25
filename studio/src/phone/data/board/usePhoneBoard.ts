import { useQuery } from "@apollo/client/react";
import { useMemo } from "react";

import { useAgentStatusSelection } from "../../../features/agents/status/hooks";
import { LoadModuleLinksDocument } from "../../../features/module-links/generated/moduleLinks.documents";
import { WorkTrackerProjectOpenDocument } from "../../../features/projects/generated/projects.documents";
import type { WorkTrackerProjectOpenQuery } from "../../../features/projects/generated/projects.documents";
import { LoadLaunchChoicesDocument } from "../../../features/settings/generated/launchChoices.documents";
import { decodeLaunchChoices } from "../../../features/settings/launch-choices/launchChoices";
import { compactWorktrackerId } from "../../../shared/api/generatedWorktracker";
import { studioApolloClient } from "../../../shared/apollo/client";
import type { AgentStatusData } from "../../../features/agents/status/types";
import { PhoneConversationsDocument } from "../generated/phoneConversations.documents";
import { PhoneTicketsDocument } from "../generated/phoneTickets.documents";
import type { PhoneBoard } from "../phoneData";
import { conversationRuns, moduleConversations, sameConversationRuns } from "./moduleConversations";
import { boardWithoutRuns, boardWithRuns } from "./phoneBoard";
import { phoneCatalog, type PhoneCatalog } from "./phoneCatalog";
import { runsByTicket, sameRuns } from "./runChoice";

export interface PhoneBoardData {
  readonly board: PhoneBoard;
  readonly catalog: PhoneCatalog;
}

const selectRuns = (holding: AgentStatusData) => runsByTicket(holding.runs);
const selectConversations = (holding: AgentStatusData) => conversationRuns(holding.runs);

/** The board as the cache holds it, or null before the first load. It never fetches. */
export function usePhoneBoard(projectId: string | null): PhoneBoardData | null {
  const shared = { client: studioApolloClient(), fetchPolicy: "cache-only" } as const;
  const byProject = projectId
    ? { ...shared, variables: { projectId: compactWorktrackerId(projectId) } }
    : { ...shared, skip: true, variables: { projectId: "" } };
  const open = useQuery(WorkTrackerProjectOpenDocument, byProject).data;
  const tickets = useQuery(PhoneTicketsDocument, byProject).data;
  const conversationRows = useQuery(PhoneConversationsDocument, byProject).data?.conversations;
  const links = useQuery(LoadModuleLinksDocument, shared).data;
  // Not saved with the board: without it the phone offers the state's own agent.
  const choices = useQuery(LoadLaunchChoicesDocument, shared).data?.launch_choice_setting?.value;
  const runs = useAgentStatusSelection(selectRuns, sameRuns);
  const held = useAgentStatusSelection(selectConversations, sameConversationRuns);

  const catalog = useMemo(
    () => open && links ? phoneCatalog(open as WorkTrackerProjectOpenQuery, links, decodeLaunchChoices(choices)) : null,
    [open, links, choices],
  );
  const rows = tickets?.tickets.nodes;
  const withoutRuns = useMemo(
    () => catalog && rows ? boardWithoutRuns(rows, catalog) : null,
    [catalog, rows],
  );
  const conversations = useMemo(
    () => catalog ? moduleConversations(conversationRows ?? [], held, catalog.moduleById) : [],
    [catalog, conversationRows, held],
  );
  return useMemo(
    () => catalog && withoutRuns
      ? { catalog, board: boardWithRuns(withoutRuns, runs, conversations) }
      : null,
    [catalog, withoutRuns, runs, conversations],
  );
}
