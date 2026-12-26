import { useQuery } from "@apollo/client/react";
import { useMemo } from "react";

import { LoadModuleLinksDocument } from "../../../../features/module-links/generated/moduleLinks.documents";
import {
  WorkTrackerProjectOpenDocument,
  type WorkTrackerProjectOpenQuery,
} from "../../../../features/projects/generated/projects.documents";
import { compactWorktrackerId } from "../../../../shared/api/generatedWorktracker";
import { studioApolloClient } from "../../../../shared/apollo/client";
import { phoneCatalog, type PhoneCatalog } from "../../../data/board/phoneCatalog";
import { usePhoneSession } from "../../../data/phoneSession";

/** The project's types, workflows and models, as the board was made with. It never fetches. */
export function usePhoneCatalog(): PhoneCatalog | null {
  const { projectId } = usePhoneSession();
  const shared = { client: studioApolloClient(), fetchPolicy: "cache-only" } as const;
  const open = useQuery(WorkTrackerProjectOpenDocument, {
    ...shared,
    variables: { projectId: compactWorktrackerId(projectId ?? "") },
    skip: !projectId,
  }).data;
  const links = useQuery(LoadModuleLinksDocument, shared).data;
  return useMemo(
    () => open && links ? phoneCatalog(open as WorkTrackerProjectOpenQuery, links) : null,
    [open, links],
  );
}
