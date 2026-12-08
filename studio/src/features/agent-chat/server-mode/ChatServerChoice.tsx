import { useId, useState } from "react";
import type { ChatServerMode, ChatServerRefusal } from "../../../runtime/chatServerPayload";
import { SegmentedControl } from "../../../shared/ui/SegmentedControl";
import {
  CHAT_SERVER_LABEL,
  CHAT_SERVER_OPTIONS,
  SAVING_DELAY_MS,
  SERVER_COPY,
  overriddenByText,
  refusalSentence,
} from "./chatServerCopy";
import { setChatServerMode } from "./chatServerStore";
import { ChatServerNotice } from "./ChatServerNotice";
import { useDelayedFlag } from "./useDelayedFlag";

/**
 * The radio group "Chat server". Choosing saves at once, like the
 * default-host control; a refusal is shown beside it and the group keeps
 * the keyboard. Disabled only while reading and when an environment setting
 * decides the mode.
 */
export function ChatServerChoice({
  value,
  reading,
  overriddenBy,
}: {
  value: ChatServerMode;
  reading: boolean;
  overriddenBy: string | null;
}) {
  const noticeId = useId();
  const overrideId = useId();
  const [saving, setSaving] = useState<ChatServerMode | null>(null);
  const [refusal, setRefusal] = useState<ChatServerRefusal | null>(null);
  const savingShown = useDelayedFlag(saving !== null, SAVING_DELAY_MS);

  async function choose(mode: ChatServerMode): Promise<void> {
    setRefusal(null);
    setSaving(mode);
    const refused = await setChatServerMode(mode);
    setSaving(null);
    setRefusal(refused);
  }

  const override = overriddenBy ? overriddenByText(overriddenBy) : null;
  const notice = refusal ? refusalSentence(refusal) : savingShown ? SERVER_COPY.saving : "";
  return (
    <div className="mt-2">
      <div className="flex flex-wrap items-center gap-3">
        <SegmentedControl
          label={CHAT_SERVER_LABEL}
          options={CHAT_SERVER_OPTIONS}
          value={saving ?? value}
          onChange={(mode) => void choose(mode)}
          disabled={reading || override !== null}
          busy={saving !== null}
          describedBy={[override ? overrideId : null, noticeId].filter(Boolean).join(" ")}
        />
        <ChatServerNotice
          id={noticeId}
          testId="chat-server-choice-notice"
          text={notice}
          tone={refusal ? "error" : "neutral"}
        />
      </div>
      {override ? (
        <p id={overrideId} data-testid="chat-server-override" className="mt-2 text-sm text-text-muted">
          {override.lead}
          {override.code ? (
            <>
              {" "}
              <code className="font-mono text-text-secondary">{override.code}</code>
            </>
          ) : null}
        </p>
      ) : null}
    </div>
  );
}
