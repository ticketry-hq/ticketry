import { studioRuntime } from "../../runtime";
import { declareMutation, executeDeclaredMutation } from "../../shared/apollo/declaredMutation";
import { RemoveBoardMacDocument } from "./generated/boardSharing.documents";

/**
 * Remove another Mac from this board through the GraphQL exception, the one
 * write path for removal. The departed list lives in the runtime's sharing
 * status, so a committed removal asks the runtime to read it again.
 */
const remove = declareMutation({
  document: RemoveBoardMacDocument,
  variables: (macId: string) => ({ macId }),
  root: "remove_board_mac",
  committed: () => studioRuntime().boardSharing?.refresh?.(),
});

export function removeBoardMac(macId: string) {
  return executeDeclaredMutation(remove, macId);
}
