import { useId } from "react";
import type { ChatDeviceChoices } from "../../agent-chat/server-mode/useChatDeviceChoices";

/** Chooses an exact device for this conversation. An empty value leaves native default resolution. */
export function ComposerChatDevice({
  devices,
  value,
  onChange,
  busy,
  unavailable,
}: {
  devices: ChatDeviceChoices;
  value: string;
  onChange: (environmentId: string) => void;
  busy: boolean;
  unavailable: string | null;
}) {
  const note = useId();
  const missing = value && !devices.options.some((option) => option.environmentId === value);
  return (
    <>
      <select
        aria-label="Chat device"
        aria-disabled={busy || undefined}
        aria-describedby={unavailable ? note : undefined}
        value={value}
        onChange={(event) => { if (!busy) onChange(event.target.value); }}
        className="border border-pane-border bg-pane-bg px-1 text-xs text-text-secondary outline-none hover:border-focus-accent focus-visible:border-focus-accent"
      >
        <option value="">Default ({devices.defaultDevice.label})</option>
        {missing ? <option value={value} disabled>Unavailable chat device</option> : null}
        {devices.options.filter((option) => option.environmentId).map((option) => (
          <option key={option.environmentId} value={option.environmentId!} disabled={option.unavailable !== null}>
            {option.label}
          </option>
        ))}
      </select>
      {unavailable ? <span id={note} role="status" className="text-xs text-lifecycle-attention">{unavailable}</span> : null}
    </>
  );
}
