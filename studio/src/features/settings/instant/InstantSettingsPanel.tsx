import { useMemo } from "react";
import { executeDeclaredMutation } from "../../../shared/apollo/declaredMutation";
import { DescriptorEditor } from "../../../shared/editorLifecycle";
import { SETTINGS_SECTION_HEADING_CLASS } from "../../../shared/ui/SettingsPrimitives";
import { DEFAULT_INSTANT_LAUNCH_SETTINGS } from "../instantLaunchSettings";
import { ChatHostInstallPanel, useChatOffered } from "../../agent-chat";
import { ChatServerBlock, useChatServerLaunchMode } from "../../agent-chat/server-mode";
import { DefaultHostControl } from "./DefaultHostControl";
import { enqueueInstantLaunchSave } from "./instantLaunchSaveQueue";
import { useInstantLaunchSettingQuery } from "./instantLaunchSettingQuery";
import { instantLaunchSettingUpdate } from "./instantLaunchSettingUpdate";
import { starterPromptEditor, type StarterPromptDraft } from "./starterPromptEditor";

/** The host keeps one instant launch setting, so the editor has one identity. */
const INSTANT_LAUNCH_IDENTITY = "instant_launch";

export function InstantSettingsPanel({
  focusPrompt = false,
  showHeading = true,
}: {
  focusPrompt?: boolean;
  showHeading?: boolean;
}) {
  const setting = useInstantLaunchSettingQuery();
  // The Chat host panel sits under Default host, and like it only where Chat is offered.
  const chatOffered = useChatOffered();
  // The install panel belongs to the built-in server: hidden once this launch is read as attached.
  const attachedLaunch = useChatServerLaunchMode() === "attached";
  // A failed read leaves an empty, saveable prompt, as before the Apollo read.
  const saved = setting.error ? DEFAULT_INSTANT_LAUNCH_SETTINGS : setting.data;
  const authoritative = useMemo<StarterPromptDraft | undefined>(
    () => (saved ? { initialPrompt: saved.initialPrompt } : undefined),
    [saved],
  );

  return (
    <div className="space-y-5">
      {showHeading ? (
        <header>
          <h2 className={SETTINGS_SECTION_HEADING_CLASS}>Conversations</h2>
          <p className="mt-0.5 text-sm text-text-muted">
            Defaults applied to every new conversation.
          </p>
        </header>
      ) : null}
      <DescriptorEditor
        definition={starterPromptEditor}
        identity={INSTANT_LAUNCH_IDENTITY}
        authoritative={authoritative}
        loading={setting.loading}
        loadError={setting.error}
        mode="commit"
        focusFirstField={focusPrompt}
        save={async (draft) => {
          // Auto-close has no control; the stored value passes through
          // unchanged. The host is left out, so the server keeps its own.
          const persisted = await enqueueInstantLaunchSave(() =>
            executeDeclaredMutation(instantLaunchSettingUpdate, {
              initialPrompt: draft.initialPrompt,
              autoClose: saved?.autoClose ?? false,
            })
          );
          return { initialPrompt: persisted.initialPrompt };
        }}
      />
      <DefaultHostControl
        saved={setting.data?.defaultHost}
        loading={setting.loading}
        loadError={setting.error}
        onRetryLoad={setting.retry}
      />
      {chatOffered ? <ChatServerBlock /> : null}
      {chatOffered && !attachedLaunch ? <ChatHostInstallPanel /> : null}
    </div>
  );
}
