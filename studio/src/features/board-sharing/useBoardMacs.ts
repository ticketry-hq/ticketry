import { useQuery } from "@apollo/client/react";
import { studioApolloClient } from "../../shared/apollo/client";
import { LoadBoardSharingMacsDocument } from "./generated/boardSharing.documents";

export function useBoardMacs(enabled: boolean) {
  return useQuery(LoadBoardSharingMacsDocument, {
    client: studioApolloClient(),
    skip: !enabled,
    fetchPolicy: "cache-and-network",
  });
}
