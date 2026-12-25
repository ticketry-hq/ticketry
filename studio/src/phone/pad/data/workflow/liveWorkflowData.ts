import { useQuery } from "@apollo/client/react";
import { useMemo } from "react";

import {
  WorkTrackerProjectOpenDocument,
  type WorkTrackerProjectOpenQuery,
} from "../../../../features/projects/generated/projects.documents";
import { compactWorktrackerId } from "../../../../shared/api/generatedWorktracker";
import { studioApolloClient } from "../../../../shared/apollo/client";
import { notConnectedMessage } from "../../../data/actions/refusalMessages";
import type { Loaded } from "../../../data/phoneData";
import { usePhoneSession } from "../../../data/phoneSession";
import { saveStateRules, type KnownRules } from "./saveStateRules";
import { rulesOfState, workflowsOf } from "./stateRules";
import type { RulesOfState, WorkflowData } from "./workflowData";

const GONE: Loaded<RulesOfState> = { status: "failed", message: "The rules are not loaded yet." };

/** The rules are part of the board, so the live stream keeps them as new as the rest of it. */
export function liveWorkflowData(): WorkflowData {
  return {
    useStateRules(stateId) {
      const { projectId } = usePhoneSession();
      const { data } = useQuery(WorkTrackerProjectOpenDocument, {
        client: studioApolloClient(),
        fetchPolicy: "cache-only",
        variables: { projectId: compactWorktrackerId(projectId ?? "") },
        skip: !projectId,
      });
      return useMemo(() => {
        const value = data && rulesOfState(data as WorkTrackerProjectOpenQuery, stateId);
        return value ? { status: "ready", value } : GONE;
      }, [data, stateId]);
    },

    async saveStateRules(input) {
      const { connection, projectId } = usePhoneSession.getState();
      const offline = notConnectedMessage(connection);
      if (offline || !projectId) {
        return { ok: false, message: offline ?? "Still connecting to your Mac. Try again in a moment." };
      }
      return saveStateRules(input, () => knownRules(projectId, input.stateId));
    },
  };
}

function knownRules(projectId: string, stateId: string): KnownRules | null {
  const open = studioApolloClient().readQuery({
    query: WorkTrackerProjectOpenDocument,
    variables: { projectId: compactWorktrackerId(projectId) },
  }) as WorkTrackerProjectOpenQuery | null;
  const catalog = open && workflowsOf(open);
  const state = open && rulesOfState(open, stateId);
  return catalog && state ? { projectId, catalog, state } : null;
}
