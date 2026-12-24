import { useEffect, useId, useState } from "react";
import { useQuery } from "@apollo/client/react";
import { isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { declareMutation, executeDeclaredMutation } from "../../../shared/apollo/declaredMutation";
import { studioApolloClient } from "../../../shared/apollo/client";
import {
  SETTINGS_SWITCH_CLASS, SettingsStatusLine, SettingsSubsection, settingsButtonClass,
} from "../../../shared/ui/SettingsPrimitives";
import {
  LoadBackgroundSettingDocument, UpdateBackgroundSettingDocument,
} from "../generated/background.documents";

const update = declareMutation({
  document: UpdateBackgroundSettingDocument,
  variables: (enabled: boolean) => ({ enabled }),
  root: "update_background_setting",
  membership: (cache, setting) => {
    cache.writeQuery({
      query: LoadBackgroundSettingDocument,
      data: { background_setting: setting },
    });
  },
  result: (setting) => setting.value === true,
});

export function BackgroundSettingPanel() {
  const hint = useId();
  const status = useId();
  const query = useQuery(LoadBackgroundSettingDocument, {
    client: studioApolloClient(),
    fetchPolicy: "cache-and-network",
  });
  const { refetch } = query;
  const [pending, setPending] = useState<boolean | null>(null);
  const [saveError, setSaveError] = useState(false);
  const [loginError, setLoginError] = useState(false);
  useEffect(() => {
    if (!isTauri()) return;
    let disposed = false;
    let stop: (() => void) | undefined;
    void listen<{ loginError: boolean }>("desktop-background-setting-changed", ({ payload }) => {
      if (disposed) return;
      setLoginError(payload.loginError);
      void refetch().catch(() => {});
    }).then((unlisten) => {
      if (disposed) unlisten();
      else stop = unlisten;
    }).catch(() => {});
    return () => {
      disposed = true;
      stop?.();
    };
  }, [refetch]);

  const save = async (enabled: boolean) => {
    if (pending !== null || !query.data) return;
    setPending(enabled);
    setSaveError(false);
    try {
      await executeDeclaredMutation(update, enabled);
    } catch {
      setSaveError(true);
    } finally {
      setPending(null);
    }
  };

  const checked = pending ?? (query.data?.background_setting?.value === true);
  const unavailable = !query.data || pending !== null;
  return (
    <SettingsSubsection title="Startup" headingRole="section">
      <label className="flex items-center gap-3">
        <input
          type="checkbox"
          role="switch"
          aria-checked={checked}
          aria-disabled={unavailable || undefined}
          aria-describedby={`${hint} ${status}`}
          checked={checked}
          onChange={(event) => void save(event.currentTarget.checked)}
          className={SETTINGS_SWITCH_CLASS}
        />
        <span className="text-sm text-text-primary">Keep Ticketry running in the background</span>
      </label>
      <p className="mt-2 text-sm text-text-muted" id={hint}>
        Keep working after the window closes. Installed copies also start hidden when you log in.
      </p>
      <div className="mt-2 space-y-2" id={status}>
        {pending !== null && <p className="text-sm text-text-muted" role="status">Saving…</p>}
        {query.error && (
          <SettingsStatusLine tone="danger">
            The background setting could not be loaded.{" "}
            <button type="button" className={settingsButtonClass("secondary")}
              onClick={() => { void refetch().catch(() => {}); }}>Retry</button>
          </SettingsStatusLine>
        )}
        {saveError && <SettingsStatusLine tone="danger">The background setting could not be saved.</SettingsStatusLine>}
        {loginError && <SettingsStatusLine tone="danger">
          macOS login registration could not be updated. Try the switch again.
        </SettingsStatusLine>}
      </div>
    </SettingsSubsection>
  );
}
