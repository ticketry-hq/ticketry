import { gql, type ApolloCache } from "@apollo/client";

const acceptedTitleFragment = gql`
  fragment AcceptedInstantRunTicketTitle on InstantRunTicket {
    acceptedTitle @client
  }
`;

/** Show the name Codex gave a conversation, unless a person named it. A blank name changes nothing. */
export function writeAcceptedConversationTitle(
  cache: ApolloCache,
  agentRunId: string,
  title: string | null | undefined,
): void {
  if (!title?.trim()) return;
  const id = cache.identify({ __typename: "InstantRunTicket", agent_run_id: agentRunId });
  if (!id) return;
  cache.writeFragment({ id, fragment: acceptedTitleFragment, data: { acceptedTitle: title } });
}
