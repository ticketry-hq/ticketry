import { useMemo } from "react";
import { useQuery } from "@apollo/client/react";
import { studioApolloClient } from "../../../shared/apollo/client";
import { LoadInstantLaunchSettingDocument } from "../generated/instantLaunch.documents";
import {
  decodeInstantLaunchSettings,
  type InstantLaunchSettings,
} from "../instantLaunchSettings";

/**
 * The saved instant launch setting, watched in Apollo. `data` is `undefined`
 * until the read lands; the update declaration writes its authoritative
 * response back into this read. `retry` reads it again after a failure.
 */
export function useInstantLaunchSettingQuery(): {
  data: InstantLaunchSettings | undefined;
  loading: boolean;
  error: unknown;
  retry: () => void;
} {
  const query = useQuery(LoadInstantLaunchSettingDocument, {
    client: studioApolloClient(),
    notifyOnNetworkStatusChange: true,
  });
  const data = useMemo(
    () => query.data
      ? decodeInstantLaunchSettings(query.data.instant_launch_setting?.value)
      : undefined,
    [query.data],
  );
  const { refetch } = query;
  const retry = useMemo(
    () => () => {
      void refetch().catch(() => undefined);
    },
    [refetch],
  );
  return { data, loading: query.loading, error: query.error, retry };
}

/** The saved setting as the cache holds it now, or `undefined` before the read. */
export function cachedInstantLaunchSettings(): InstantLaunchSettings | undefined {
  const cached = studioApolloClient().readQuery({ query: LoadInstantLaunchSettingDocument });
  return cached ? decodeInstantLaunchSettings(cached.instant_launch_setting?.value) : undefined;
}
