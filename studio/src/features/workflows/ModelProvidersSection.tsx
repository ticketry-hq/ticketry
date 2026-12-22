import { CONFIGURABLE_PROVIDERS } from "./launchBindingValidation";
import { ModelRefreshControl } from "./ModelRefreshControl";
import type { ConfigurableProvider } from "../../shared/api/types";
import {
  SETTINGS_CHECKBOX_CLASS,
  SettingsSubsection,
} from "../../shared/ui/SettingsPrimitives";

interface ModelProvidersSectionProps {
  activated: ConfigurableProvider[];
  /** The saved activation, or undefined while the catalog has not loaded. */
  savedProviders: ConfigurableProvider[] | undefined;
  saving: boolean;
  onToggle: (provider: ConfigurableProvider, active: boolean) => void;
}

export function ModelProvidersSection({
  activated,
  savedProviders,
  saving,
  onToggle,
}: ModelProvidersSectionProps) {
  return (
    <SettingsSubsection
      title="Providers"
      description="Only activated providers appear in launch selectors."
    >
      <ul className="mt-2 divide-y divide-pane-border/70">
        {CONFIGURABLE_PROVIDERS.map((provider) => {
          const active = activated.includes(provider);
          return (
            <li
              key={provider}
              className="flex items-center justify-between gap-4 py-2"
            >
              <div className="min-w-0">
                <span className="text-sm text-text-primary">{provider}</span>
              </div>
              <label className="flex shrink-0 items-center gap-2 text-sm text-text-muted">
                <input
                  type="checkbox"
                  aria-label={`Activate ${provider}`}
                  checked={active}
                  disabled={saving}
                  onChange={(event) =>
                    onToggle(provider, event.target.checked)}
                  className={SETTINGS_CHECKBOX_CLASS}
                />
                {active ? "On" : "Off"}
              </label>
            </li>
          );
        })}
      </ul>
      {savedProviders ? (
        <ModelRefreshControl savedProviders={savedProviders} saving={saving} />
      ) : null}
    </SettingsSubsection>
  );
}
