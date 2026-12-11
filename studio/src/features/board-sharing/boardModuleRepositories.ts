import type { BoardModuleRepository } from "../../runtime/moduleRepository";
import { compactWorktrackerId } from "../../shared/api/generatedWorktracker";
import { studioApolloClient } from "../../shared/apollo/client";
import { localBoardMac } from "./boardSharingState";
import { LoadBoardModuleRepositoriesDocument } from "./generated/boardModuleRepository.documents";

export async function readBoardModuleRepositories(
  moduleId: string,
  fetchPolicy: "cache-first" | "network-only",
): Promise<BoardModuleRepository[]> {
  const { data } = await studioApolloClient().query({
    query: LoadBoardModuleRepositoriesDocument,
    variables: { module: compactWorktrackerId(moduleId) },
    fetchPolicy,
  });
  const local = localBoardMac();
  const distinct = new Map<string, BoardModuleRepository>();
  for (const node of data?.boardModuleFolderPresence.nodes ?? []) {
    const address = node.repositoryAddress;
    if (address && node.boardMacId !== local && !distinct.has(address)) {
      distinct.set(address, { sourceMacId: node.boardMacId, repositoryAddress: address });
    }
  }
  return [...distinct.values()];
}
