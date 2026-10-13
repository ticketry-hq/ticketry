import { ApolloLink, type DocumentNode, type InMemoryCache } from "@apollo/client";
import { getMainDefinition } from "@apollo/client/utilities";
import { OperationTypeNode } from "graphql";
import { mergeMap, of } from "rxjs";

/** Operation context flag set by a read that supersedes every earlier read of its key. */
export const SUPERSEDES_EARLIER_READS = "supersedesEarlierReads";

/**
 * The cache's own store names for the root fields a query selects.
 *
 * Differently named queries that select the same root field with the same
 * arguments write the same normalized list, so freshness is keyed by these
 * names rather than by operation name.
 */
function rootFieldStoreNames(
  cache: InMemoryCache,
  query: DocumentNode,
  variables: Record<string, unknown>,
): string[] {
  const names = new Set<string>();
  type SelectionSet = ReturnType<typeof getMainDefinition>["selectionSet"];
  const visit = (selectionSet: SelectionSet): void => {
    for (const selection of selectionSet.selections) {
      if (selection.kind === "Field") {
        if (selection.name.value === "__typename") continue;
        names.add(cache.policies.getStoreFieldName({
          typename: "Query",
          fieldName: selection.name.value,
          field: selection,
          variables,
        }));
      } else if (selection.kind === "InlineFragment") {
        visit(selection.selectionSet);
      } else {
        const fragment = query.definitions.find((definition) =>
          definition.kind === "FragmentDefinition"
          && definition.name.value === selection.name.value);
        if (fragment?.kind === "FragmentDefinition") visit(fragment.selectionSet);
      }
    }
  };
  visit(getMainDefinition(query).selectionSet);
  return [...names];
}

/**
 * Keep a committed write's cache effects when an earlier read of the same
 * root fields lands after it.
 *
 * A declared mutation's refresh marks its reads with
 * `SUPERSEDES_EARLIER_READS`. A marked read starts only after its write
 * committed, so starting it is the boundary for every root field it selects:
 * any read selecting one of those fields with the same arguments that started
 * earlier, marked or not and whatever its operation name, may hold pre-write
 * data. That holds whether or not the marked read later succeeds. A stale read
 * is answered from the cache, which already holds the committed write, instead
 * of writing older list membership back; when the cache cannot answer it, the
 * read is sent again rather than falling back to the stale payload. So neither
 * a pre-write read nor an earlier write's refresh that lands later can undo a
 * write. Reads that start after the latest marked read keep Apollo's ordinary
 * behavior.
 */
export function createSupersededReadLink(cache: InMemoryCache): ApolloLink {
  let sequence = 0;
  const supersededBefore = new Map<string, number>();
  return new ApolloLink((operation, forward) => {
    if (operation.operationType !== OperationTypeNode.QUERY) return forward(operation);
    const fields = rootFieldStoreNames(cache, operation.query, operation.variables);
    const supersedes = operation.getContext()[SUPERSEDES_EARLIER_READS] === true;
    // A re-sent stale read starts after the boundary and never moves it.
    const read = (marksBoundary: boolean): ReturnType<typeof forward> => {
      const started = ++sequence;
      if (marksBoundary) for (const field of fields) supersededBefore.set(field, started);
      return forward(operation).pipe(mergeMap((result) => {
        if (result.data === undefined || result.data === null) return of(result);
        if (fields.every((field) => started >= (supersededBefore.get(field) ?? 0))) {
          return of(result);
        }
        const current = cache.readQuery({ query: operation.query, variables: operation.variables });
        return current ? of({ ...result, data: current }) : read(false);
      }));
    };
    return read(supersedes);
  });
}
