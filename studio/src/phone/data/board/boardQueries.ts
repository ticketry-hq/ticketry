import { LoadModuleLinksDocument } from "../../../features/module-links/generated/moduleLinks.documents";
import type { LoadModuleLinksQuery } from "../../../features/module-links/generated/moduleLinks.documents";
import { WorkTrackerProjectOpenDocument } from "../../../features/projects/generated/projects.documents";
import type { WorkTrackerProjectOpenQuery } from "../../../features/projects/generated/projects.documents";
import { readProjectOpen, readProjects } from "../../../features/projects/queries/readTransport";
import { LoadLaunchChoicesDocument } from "../../../features/settings/generated/launchChoices.documents";
import { compactWorktrackerId } from "../../../shared/api/generatedWorktracker";
import { studioApolloClient } from "../../../shared/apollo/client";
import { PhoneTicketsDocument, type PhoneTicketsQuery } from "../generated/phoneTickets.documents";

/** The project this phone shows: the one it showed last, else the oldest. */
export async function findProject(remembered: string | null): Promise<string | null> {
  const projects = await readProjects();
  return (projects.find(({ id }) => id === remembered) ?? projects[0])?.id ?? null;
}

export async function loadTickets(projectId: string): Promise<void> {
  await studioApolloClient().query({
    query: PhoneTicketsDocument,
    variables: { projectId: compactWorktrackerId(projectId) },
    fetchPolicy: "network-only",
  });
}

/** States, types, modules, agents, saved models, and which modules have a folder. */
export async function loadCatalog(projectId: string): Promise<void> {
  await Promise.all([
    readProjectOpen(projectId),
    studioApolloClient().query({ query: LoadModuleLinksDocument, fetchPolicy: "network-only" }),
    studioApolloClient().query({ query: LoadLaunchChoicesDocument, fetchPolicy: "network-only" }),
  ]);
}

/** The three answers a board is made of. */
export interface BoardRows {
  readonly project: WorkTrackerProjectOpenQuery;
  readonly tickets: PhoneTicketsQuery;
  readonly links: LoadModuleLinksQuery;
}

/** What the cache holds now, or null before the first load. */
export function readBoardRows(projectId: string): BoardRows | null {
  const { cache } = studioApolloClient();
  const variables = { projectId: compactWorktrackerId(projectId) };
  const project = cache.readQuery({ query: WorkTrackerProjectOpenDocument, variables });
  const tickets = cache.readQuery({ query: PhoneTicketsDocument, variables });
  const links = cache.readQuery({ query: LoadModuleLinksDocument });
  return project && tickets && links ? { project, tickets, links } : null;
}

export function writeBoardRows(projectId: string, rows: BoardRows): void {
  const { cache } = studioApolloClient();
  const variables = { projectId: compactWorktrackerId(projectId) };
  cache.batch({
    update() {
      cache.writeQuery({ query: WorkTrackerProjectOpenDocument, variables, data: rows.project });
      cache.writeQuery({ query: PhoneTicketsDocument, variables, data: rows.tickets });
      cache.writeQuery({ query: LoadModuleLinksDocument, data: rows.links });
    },
  });
}
