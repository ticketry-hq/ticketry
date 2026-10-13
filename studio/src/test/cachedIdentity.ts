import { studioApolloClient } from "../shared/apollo/client";

/**
 * Whether the Studio Apollo cache stores this normalized entity.
 *
 * The key is resolved through `cache.identify`, so the assertion follows the
 * repository's real type policies instead of a hand-written key. `optimistic`
 * reads through any optimistic layer still applied.
 */
export function isCachedIdentity(
  __typename: string,
  id: string | number,
  { optimistic = false }: { optimistic?: boolean } = {},
): boolean {
  const cache = studioApolloClient().cache;
  const key = cache.identify({ __typename, id });
  if (key === undefined) throw new Error(`${__typename} has no cache identity for ${id}.`);
  return key in (cache.extract(optimistic) as object);
}
