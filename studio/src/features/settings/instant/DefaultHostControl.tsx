import { useEffect, useId, useState } from "react";
import { executeDeclaredMutation } from "../../../shared/apollo/declaredMutation";
import { SegmentedControl, type SegmentedOption } from "../../../shared/ui/SegmentedControl";
import {
  SETTINGS_EYEBROW_CLASS,
  SettingsStatusLine,
  settingsButtonClass,
} from "../../../shared/ui/SettingsPrimitives";
import {
  attachedHostSentence,
  isAttachedLaunch,
  useChatHostInstall,
  useChatHostStatus,
  useChatOffered,
} from "../../agent-chat";
import { useChatDeviceChoices } from "../../agent-chat/server-mode/useChatDeviceChoices";
import type { DefaultHost, InstantLaunchSettings } from "../instantLaunchSettings";
import { cachedInstantLaunchSettings } from "./instantLaunchSettingQuery";
import { enqueueInstantLaunchSave } from "./instantLaunchSaveQueue";
import { instantLaunchDefaultHostUpdate } from "./instantLaunchSettingUpdate";

const HOST_OPTIONS: readonly SegmentedOption<DefaultHost>[] = [
  { value: "terminal", label: "Terminal" },
  { value: "t3_thread", label: "Chat" },
];

/** The spinner waits this long, so a quick save never flickers. */
export const DEFAULT_HOST_SPINNER_DELAY_MS = 300;

const TERMINAL_FALLBACK = "When a chat cannot start, you can start it in a terminal instead.";
const CHAT_UNAVAILABLE_NOTE = `Chat host is not running. ${TERMINAL_FALLBACK}`;

/** An attached launch names T3 Code (the person's own server), never the chat host. */
export function attachedUnavailableNote(host: Parameters<typeof attachedHostSentence>[0]): string {
  return host.state === "starting"
    ? `Connecting to T3 Code… ${TERMINAL_FALLBACK}`
    : `${attachedHostSentence(host)} ${TERMINAL_FALLBACK}`;
}

/** Chat chosen while the chat host needs a download; the panel is directly below. */
export const CHAT_NEEDS_INSTALL_NOTE = "Chat needs the chat host. Download it below.";
/** A complete download only needs Finish installing, which downloads nothing (D-45). */
export const CHAT_NEEDS_FINISH_NOTE = "Chat needs the chat host. Finish installing it below.";

/** Install states the person resolves with a click in the Chat host panel. */
const INSTALL_NEEDED = new Set(["notInstalled", "updateNeeded", "failed", "damaged"]);

type SaveState =
  | { readonly kind: "idle" }
  | { readonly kind: "saving"; readonly host: DefaultHost }
  | { readonly kind: "failed"; readonly host: DefaultHost };

const IDLE: SaveState = { kind: "idle" };
const SECTION_CLASS = "border-t border-pane-border pt-4";

/**
 * Saves only the host. The prompt and auto-close sent with it are the saved
 * ones read from the cache when the save runs, never the editor's draft.
 */
async function saveDefaultHost(host: DefaultHost): Promise<InstantLaunchSettings> {
  return enqueueInstantLaunchSave(() => {
    const saved = cachedInstantLaunchSettings();
    if (!saved) throw new Error("The conversation settings are not loaded.");
    return executeDeclaredMutation(instantLaunchDefaultHostUpdate, {
      initialPrompt: saved.initialPrompt,
      autoClose: saved.autoClose,
      defaultHost: host,
    });
  });
}

/**
 * Settings > Conversations "New agents start in": where a Conversation the
 * composer does not place, and a ticket run nobody chose a host for, runs. Each change saves at once. Builds without chat,
 * and Macs that cannot run it (D-46), show nothing.
 */
export function DefaultHostControl({
  saved,
  loading,
  loadError,
  onRetryLoad,
}: {
  saved: DefaultHost | undefined;
  loading: boolean;
  loadError: unknown;
  onRetryLoad: () => void;
}) {
  if (!useChatOffered()) return null;
  return (
    <DefaultHostChoice
      saved={saved}
      loading={loading}
      loadError={loadError}
      onRetryLoad={onRetryLoad}
    />
  );
}

function DefaultHostChoice({
  saved,
  loading,
  loadError,
  onRetryLoad,
}: {
  saved: DefaultHost | undefined;
  loading: boolean;
  loadError: unknown;
  onRetryLoad: () => void;
}) {
  const headingId = useId();
  const noteId = useId();
  const errorId = useId();
  const devices = useChatDeviceChoices();
  const host = useChatHostStatus();
  const hostStatus = host.state;
  const install = useChatHostInstall();
  const attached = isAttachedLaunch(install);
  const installState = install?.state ?? null;
  const downloaded = install?.state === "notInstalled" && install.complete;
  const [save, setSave] = useState<SaveState>(IDLE);
  const [spinner, setSpinner] = useState(false);
  const saving = save.kind === "saving";

  useEffect(() => {
    if (!saving) {
      setSpinner(false);
      return;
    }
    const timer = setTimeout(() => setSpinner(true), DEFAULT_HOST_SPINNER_DELAY_MS);
    return () => clearTimeout(timer);
  }, [saving]);

  async function choose(host: DefaultHost): Promise<void> {
    setSave({ kind: "saving", host });
    try {
      await saveDefaultHost(host);
      setSave(IDLE);
    } catch (error) {
      console.warn("[settings] default host was not saved", error);
      setSave({ kind: "failed", host });
    }
  }

  const heading = (
    <h3 id={headingId} className={SETTINGS_EYEBROW_CLASS}>New agents start in</h3>
  );
  const description = (
    <p className="mb-3 mt-1 text-sm text-text-muted">
      Applies to Conversations and ticket runs.
    </p>
  );

  // Nothing is saveable until the stored value is known: a save here would
  // send an empty starter prompt over the stored one.
  if (saved === undefined && loadError && !loading) {
    return (
      <section aria-labelledby={headingId} className={SECTION_CLASS}>
        {heading}
        {description}
        <SettingsStatusLine tone="danger" className="flex items-center gap-3">
          <span>
            <span aria-hidden="true">! </span>
            The default host could not be loaded.
          </span>
          <button
            type="button"
            onClick={onRetryLoad}
            className={settingsButtonClass("secondary", "py-0.5")}
          >
            Retry
          </button>
        </SettingsStatusLine>
      </section>
    );
  }

  const shown: DefaultHost = save.kind === "saving" ? save.host : saved ?? "terminal";
  const needsInstall = shown === "t3_thread" && installState !== null && INSTALL_NEEDED.has(installState);
  const device = devices?.defaultDevice;
  const chatNote = device
    ? device.unavailable && `${device.label}: ${device.unavailable} ${TERMINAL_FALLBACK}`
    : needsInstall ? (downloaded ? CHAT_NEEDS_FINISH_NOTE : CHAT_NEEDS_INSTALL_NOTE)
    : hostStatus !== "ready" && hostStatus !== "unknown"
      ? attached ? attachedUnavailableNote(host) : CHAT_UNAVAILABLE_NOTE
      : null;
  const describedBy = [
    chatNote ? noteId : null,
    save.kind === "failed" ? errorId : null,
  ].filter(Boolean).join(" ") || undefined;

  return (
    <section
      aria-labelledby={headingId}
      aria-busy={saving || saved === undefined}
      className={SECTION_CLASS}
    >
      {heading}
      {description}
      <div className="flex flex-wrap items-center gap-3">
        <SegmentedControl
          label="New agents start in"
          options={HOST_OPTIONS}
          value={shown}
          onChange={(host) => void choose(host)}
          disabled={saved === undefined}
          busy={saving}
          describedBy={describedBy}
        />
        {saved === undefined ? (
          <span role="status" className="text-sm text-text-muted">Loading…</span>
        ) : null}
        {spinner ? (
          <span role="status" className="flex items-center gap-1.5 text-sm text-text-muted">
            <span
              aria-hidden="true"
              className="size-3 border-2 border-text-muted border-t-transparent motion-safe:animate-spin"
            />
            Saving…
          </span>
        ) : null}
      </div>
      {chatNote ? <p id={noteId} className="mt-2 text-sm text-text-muted">{chatNote}</p> : null}
      {save.kind === "failed" ? (
        <SettingsStatusLine id={errorId} tone="danger" className="mt-2 flex items-center gap-3">
          <span>
            <span aria-hidden="true">! </span>
            The default host was not saved, so it is still{" "}
            {shown === "t3_thread" ? "Chat" : "Terminal"}.
          </span>
          <button
            type="button"
            onClick={() => void choose(save.host)}
            className={settingsButtonClass("secondary", "py-0.5")}
          >
            Retry
          </button>
        </SettingsStatusLine>
      ) : null}
    </section>
  );
}
