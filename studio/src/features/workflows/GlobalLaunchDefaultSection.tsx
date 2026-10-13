import {
  LaunchDefaultPicker,
  type LaunchDefaultPickerValue,
} from "./LaunchDefaultPicker";
import type { ProviderCapabilities } from "../../shared/api/types";
import { SettingsSubsection } from "../../shared/ui/SettingsPrimitives";

interface GlobalLaunchDefaultSectionProps {
  providerCapabilities: ProviderCapabilities[];
  codexProfiles: string[];
  value: LaunchDefaultPickerValue;
  onChange: (value: LaunchDefaultPickerValue) => void;
}

export function GlobalLaunchDefaultSection({
  providerCapabilities,
  codexProfiles,
  value,
  onChange,
}: GlobalLaunchDefaultSectionProps) {
  return (
    <SettingsSubsection
      title="Global launch default"
      description={
        <>
          Used wherever a launch configuration leaves provider, model, or
          reasoning unset, and for every automated launch.
        </>
      }
    >
      <div className="mt-2 grid gap-3 sm:grid-cols-3">
        <LaunchDefaultPicker
          providerCapabilities={providerCapabilities}
          codexProfiles={codexProfiles}
          value={value}
          onChange={onChange}
        />
      </div>
    </SettingsSubsection>
  );
}
