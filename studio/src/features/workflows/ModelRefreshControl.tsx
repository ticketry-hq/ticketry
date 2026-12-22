import { saveErrorMessage } from "../../shared/editorLifecycle";
import {
  SettingsStatusLine,
  settingsButtonClass,
} from "../../shared/ui/SettingsPrimitives";
import {
  useProviderModelRefresh,
  type ProviderModelOutcome,
} from "./providerModelRefresh";

/** "a", "a and b", "a, b and c". */
function joinNames(names: string[]): string {
  return names.length < 2
    ? names.join("")
    : `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
}

interface ModelRefreshControlProps {
  /** Providers that are on in the saved catalog, not in the unsaved draft. */
  savedProviders: string[];
  /** A settings save is in flight. */
  saving: boolean;
}

export function ModelRefreshControl({
  savedProviders,
  saving,
}: ModelRefreshControlProps) {
  const { state, refresh } = useProviderModelRefresh();
  const refreshing = state.kind === "refreshing";

  return (
    <div className="mt-3 space-y-2">
      <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
        <p id="model-refresh-hint" className="min-w-0 flex-1 basis-56 text-sm text-text-muted">
          {savedProviders.length > 0
            ? "Get the current models from each saved provider that is on. Your settings and unsaved changes are kept."
            : "Turn on a provider and save your changes to refresh its models."}
        </p>
        <button
          type="button"
          aria-describedby="model-refresh-hint"
          // Not `disabled` while refreshing: that would drop keyboard focus.
          aria-disabled={refreshing}
          disabled={!refreshing && (saving || savedProviders.length === 0)}
          onClick={() => {
            if (!refreshing) void refresh();
          }}
          className={settingsButtonClass(
            "secondary",
            "shrink-0 aria-disabled:cursor-not-allowed aria-disabled:opacity-40",
          )}
        >
          {refreshing ? "Refreshing…" : "Refresh models"}
        </button>
      </div>
      {refreshing ? (
        <p role="status" className="text-sm text-text-muted">
          Refreshing models for {joinNames(savedProviders)}…
        </p>
      ) : null}
      {state.kind === "settled" ? <RefreshOutcomes outcomes={state.outcomes} /> : null}
      {state.kind === "failed" ? (
        <SettingsStatusLine tone="danger">
          <p>Models were not refreshed: {saveErrorMessage(state.error)}</p>
          <p>Press Refresh models to try again.</p>
        </SettingsStatusLine>
      ) : null}
    </div>
  );
}

function RefreshOutcomes({ outcomes }: { outcomes: ProviderModelOutcome[] }) {
  const withStatus = (status: string) =>
    outcomes.filter((outcome) => outcome.status === status);
  const refreshed = withStatus("refreshed");
  const unavailable = withStatus("unavailable");

  return (
    <>
      {withStatus("failed").map(({ provider, detail }) => (
        <SettingsStatusLine key={provider} tone="danger">
          <p>{provider} was not refreshed: {detail}</p>
          <p>Its saved models are unchanged. Press Refresh models to try again.</p>
        </SettingsStatusLine>
      ))}
      {refreshed.length > 0 ? (
        <SettingsStatusLine tone="success">
          Refreshed models for {joinNames(refreshed.map(({ provider }) => provider))}.
          {refreshed
            .filter(({ retained_models: kept }) => kept.length > 0)
            .map(({ provider, retained_models: kept }) => (
              <p key={provider}>
                {provider} no longer lists {joinNames(kept)}. Kept because a
                workflow uses it.
              </p>
            ))}
        </SettingsStatusLine>
      ) : null}
      {unavailable.length > 0 ? (
        <p role="status" className="text-sm text-text-muted">
          No refresh available for{" "}
          {joinNames(unavailable.map(({ provider }) => provider))}. Saved
          models are unchanged.
        </p>
      ) : null}
    </>
  );
}
