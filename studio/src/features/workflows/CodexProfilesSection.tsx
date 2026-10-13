import {
  SETTINGS_FIELD_CLASS,
  SettingsSubsection,
} from "../../shared/ui/SettingsPrimitives";

interface CodexProfilesSectionProps {
  codexProfiles: string[];
  newProfile: string;
  saving: boolean;
  onNewProfileChange: (value: string) => void;
  onAdd: () => void;
  onRemove: (profile: string) => void;
}

export function CodexProfilesSection({
  codexProfiles,
  newProfile,
  saving,
  onNewProfileChange,
  onAdd,
  onRemove,
}: CodexProfilesSectionProps) {
  return (
    <SettingsSubsection
      title="Codex profiles"
      description="Ticketry stores profile names only. Codex owns their configuration."
    >
      <div className="mt-2 flex gap-2">
        <input
          aria-label="New Codex profile"
          value={newProfile}
          disabled={saving}
          onChange={(event) => onNewProfileChange(event.target.value)}
          className={SETTINGS_FIELD_CLASS}
        />
        <button
          type="button"
          disabled={!newProfile.trim() || saving}
          onClick={onAdd}
        >Add</button>
      </div>
      <ul>
        {codexProfiles.map((profile) => (
          <li key={profile} className="flex items-center justify-between py-1 text-sm">
            <span>{profile}</span>
            <button
              type="button"
              disabled={saving}
              aria-label={`Remove Codex profile ${profile}`}
              onClick={() => onRemove(profile)}
            >Remove</button>
          </li>
        ))}
      </ul>
    </SettingsSubsection>
  );
}
