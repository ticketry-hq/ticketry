import { useState } from "react";
import { useQuery } from "@apollo/client/react";

import { studioApolloClient } from "../../shared/apollo/client";
import { declareMutation, executeDeclaredMutation } from "../../shared/apollo/declaredMutation";
import {
  LoadRemoteLaunchSettingDocument,
  UpdateRemoteLaunchSettingDocument,
} from "./generated/remoteLaunchConsent.documents";

const update = declareMutation({
  document: UpdateRemoteLaunchSettingDocument,
  variables: (enabled: boolean) => ({ enabled }),
  root: "update_remote_launch_setting",
  membership: (cache, setting) => {
    cache.writeQuery({
      query: LoadRemoteLaunchSettingDocument,
      data: { remote_launch_setting: setting },
    });
  },
  result: (setting) => setting.value === true,
});

export function useRemoteLaunchConsent() {
  const query = useQuery(LoadRemoteLaunchSettingDocument, { client: studioApolloClient() });
  const [saving, setSaving] = useState(false);
  const [saveError, setSaveError] = useState(false);

  async function save(enabled: boolean) {
    if (saving || !query.data) return;
    setSaving(true);
    setSaveError(false);
    try {
      await executeDeclaredMutation(update, enabled);
    } catch {
      setSaveError(true);
    } finally {
      setSaving(false);
    }
  }

  return {
    checked: query.data?.remote_launch_setting?.value === true,
    ready: Boolean(query.data),
    loadError: Boolean(query.error),
    saving,
    saveError,
    refresh: query.refetch,
    save,
  };
}
