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
 * response back into this read.
 */
export function useInstantLaunchSettingQuery(): {
  data: InstantLaunchSettings | undefined;
  loading: boolean;
  error: unknown;
} {
  const query = useQuery(LoadInstantLaunchSettingDocument, {
    client: studioApolloClient(),
  });
  const data = useMemo(
    () => query.data
      ? decodeInstantLaunchSettings(query.data.instant_launch_setting?.value)
      : undefined,
    [query.data],
  );
  return { data, loading: query.loading, error: query.error };
}
