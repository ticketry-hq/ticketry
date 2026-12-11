import { useId, useRef, useState } from "react";
import type { ChatDevice, ChatServerMode, ChatServerRefusal } from "../../../runtime/chatServerPayload";
import { settingsButtonClass, SETTINGS_EYEBROW_CLASS } from "../../../shared/ui/SettingsPrimitives";
import { SERVER_COPY, refusalSentence } from "./chatServerCopy";
import { checkChatDevice, setChatServerMode } from "./chatServerStore";
import { ChatServerConnectForm } from "./ChatServerConnectForm";
import { ChatServerDisconnect } from "./ChatServerDisconnect";
import { ChatServerNotice } from "./ChatServerNotice";
import { chatDeviceRows, chatDeviceStatus } from "./chatDevicePresentation";

export function ChatDevices({
  headingId,
  devices,
  defaultDevice,
  defaultEnvironmentId,
  notice,
}: {
  headingId: string;
  devices: readonly ChatDevice[];
  defaultDevice: ChatServerMode;
  defaultEnvironmentId?: string | null;
  notice: string | null;
}) {
  const [saving, setSaving] = useState<string | null>(null);
  const noticeRef = useRef<HTMLDivElement>(null);
  const headingRef = useRef<HTMLHeadingElement>(null);
  const rows = chatDeviceRows(devices, defaultDevice, defaultEnvironmentId);
  return (
    <section aria-labelledby={headingId} data-testid="chat-server-block" data-state="devices" className="border-t border-pane-border pt-4">
      <h3 id={headingId} ref={headingRef} tabIndex={-1} className={SETTINGS_EYEBROW_CLASS}>Chat devices</h3>
      <div className="mt-3 divide-y divide-pane-border">
        {rows.map(({ key, device, label, isDefault }) => (
          <ChatDeviceRow
            key={key}
            device={device}
            label={label}
            isDefault={isDefault}
            savingDefault={saving === key}
            defaultSavePending={saving !== null}
            onSaveDefault={async () => {
              setSaving(key);
              try {
                return await setChatServerMode(device.kind, device.kind === "attached" ? device.environmentId ?? undefined : undefined);
              } finally {
                setSaving(null);
              }
            }}
            onConnected={() => headingRef.current?.focus()}
            onDisconnected={() => noticeRef.current?.focus()}
          />
        ))}
      </div>
      {!rows.some((row) => row.isDefault) ? (
        <ChatServerNotice text="The default chat device is disconnected." tone="warning" />
      ) : null}
      <ChatServerNotice focusRef={noticeRef} text={notice ?? ""} tone="success" testId="chat-server-after-disconnect" />
    </section>
  );
}

function ChatDeviceRow({
  device,
  label,
  isDefault,
  savingDefault,
  defaultSavePending,
  onSaveDefault,
  onConnected,
  onDisconnected,
}: {
  device: ChatDevice;
  label: string;
  isDefault: boolean;
  savingDefault: boolean;
  defaultSavePending: boolean;
  onSaveDefault: () => Promise<ChatServerRefusal | null>;
  onConnected: () => void;
  onDisconnected: () => void;
}) {
  const heading = useId();
  const lineRef = useRef<HTMLDivElement>(null);
  const connectRef = useRef<HTMLButtonElement>(null);
  const [connecting, setConnecting] = useState(false);
  const [checking, setChecking] = useState(false);
  const [refused, setRefused] = useState<ChatServerRefusal | null>(null);
  const attached = device.kind === "attached";
  const canCheck = !attached || device.environmentId !== null;
  const canDefault = !isDefault && (!attached || device.connection !== null);
  const canConnect = attached && (!device.connection ||
    device.status.reason === "signInExpired" || device.status.reason === "serverChanged");
  const status = chatDeviceStatus(device);

  return (
    <section aria-labelledby={heading} className="py-3">
      <h4 id={heading} className="text-sm font-medium text-text-primary">
        {label}
      </h4>
      <ChatServerNotice focusRef={lineRef} text={status.text} tone={status.tone} />
      <div className="mt-2 flex flex-wrap items-center gap-2">
        {isDefault ? <span className="text-xs text-text-muted">Default on this Mac</span> : null}
        {canDefault ? (
          <button
            type="button"
            aria-label={`Make ${label} the default`}
            disabled={defaultSavePending}
            aria-busy={savingDefault || undefined}
            className={settingsButtonClass("secondary")}
            onClick={async () => {
              setRefused(null);
              const refusal = await onSaveDefault();
              setRefused(refusal);
              if (!refusal) lineRef.current?.focus();
            }}
          >
            {savingDefault ? SERVER_COPY.saving : "Make default"}
          </button>
        ) : null}
        {canCheck && device.status.state !== "ready" ? (
          <button
            type="button"
            disabled={checking}
            className={settingsButtonClass("secondary")}
            onClick={async () => {
              setChecking(true);
              setRefused(null);
              const refusal = await checkChatDevice(attached ? device.environmentId ?? undefined : undefined);
              setRefused(refusal);
              setChecking(false);
              if (!refusal) lineRef.current?.focus();
            }}
          >
            {checking ? SERVER_COPY.checking : SERVER_COPY.checkAgain}
          </button>
        ) : null}
        {canConnect && !connecting ? (
          <button ref={connectRef} type="button" className={settingsButtonClass("primary")} onClick={() => setConnecting(true)}>
            {device.connection ? "Reconnect T3 Code" : "Connect T3 Code"}
          </button>
        ) : null}
      </div>
      <ChatServerNotice text={refused ? refusalSentence(refused) : ""} tone="error" />
      {canConnect && connecting ? (
        <ChatServerConnectForm
          onConnected={() => {
            setConnecting(false);
            if (device.environmentId && lineRef.current) lineRef.current.focus();
            else onConnected();
          }}
          onCancel={() => {
            setConnecting(false);
            requestAnimationFrame(() => connectRef.current?.focus());
          }}
        />
      ) : null}
      {attached && device.environmentId && device.connection ? (
        <ChatServerDisconnect environmentId={device.environmentId} onDisconnected={onDisconnected} />
      ) : null}
    </section>
  );
}
