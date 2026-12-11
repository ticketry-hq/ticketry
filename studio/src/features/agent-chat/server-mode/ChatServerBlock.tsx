import { useId, useRef } from "react";
import { SETTINGS_EYEBROW_CLASS } from "../../../shared/ui/SettingsPrimitives";
import { useChatHostInstall } from "../chatHostInstall";
import { CHAT_SERVER_LABEL, READING_DELAY_MS, SERVER_COPY, refusalSentence } from "./chatServerCopy";
import { chatServerRuntime, useChatServer } from "./chatServerStore";
import { chatServerView, type ServerLine } from "./chatServerView";
import { ChatDevices } from "./ChatDevices";
import { ChatServerChoice } from "./ChatServerChoice";
import { ChatServerConnectForm } from "./ChatServerConnectForm";
import { ChatServerDisconnect } from "./ChatServerDisconnect";
import { ChatServerNotice } from "./ChatServerNotice";
import { ChatServerStatusLine } from "./ChatServerStatusLine";
import { useDelayedFlag } from "./useDelayedFlag";
import { useRereadOnHostChange } from "./useRereadOnHostChange";

const SECTION_CLASS = "border-t border-pane-border pt-4";

/**
 * Settings > Conversations "Chat server": which T3 server chats use,
 * Ticketry's own or the person's own T3 Code (plan section 8). Browser
 * development has no chat-server commands and says so; a build without
 * chat shows nothing.
 */
export function ChatServerBlock() {
  const headingId = useId();
  if (!chatServerRuntime()) {
    return (
      <section aria-labelledby={headingId} data-testid="chat-server-block" data-state="browser" className={SECTION_CLASS}>
        <h3 id={headingId} className={SETTINGS_EYEBROW_CLASS}>{CHAT_SERVER_LABEL}</h3>
        <p className="mt-2 text-sm text-text-secondary">{SERVER_COPY.browser}</p>
      </section>
    );
  }
  return <ChatServerBody headingId={headingId} />;
}

function ChatServerBody({ headingId }: { headingId: string }) {
  const { answer, readRefusal, notice } = useChatServer();
  const pinVersion = useChatHostInstall()?.version ?? null;
  useRereadOnHostChange();
  const lineRef = useRef<HTMLDivElement>(null);
  const noticeRef = useRef<HTMLDivElement>(null);
  const waiting = answer === null && (readRefusal === null || readRefusal.refused === "notStarted");
  const readingShown = useDelayedFlag(waiting, READING_DELAY_MS);
  if (answer === null && readRefusal?.refused === "unsupported") return null;

  if (answer?.environments && answer.defaultChatDevice) {
    return <ChatDevices headingId={headingId} devices={answer.environments} defaultDevice={answer.defaultChatDevice} defaultEnvironmentId={answer.defaultEnvironmentId} notice={notice} />;
  }

  const view = answer ? chatServerView(answer, pinVersion) : null;
  const readFailed = answer === null && readRefusal !== null && !waiting;
  let line: ServerLine | null = view?.line ?? null;
  if (readFailed && readRefusal) line = { text: refusalSentence(readRefusal), tone: "error" };
  else if (waiting && readingShown) line = { text: SERVER_COPY.reading, tone: "neutral" };

  return (
    <section
      aria-labelledby={headingId}
      aria-busy={waiting || undefined}
      data-testid="chat-server-block"
      data-state={view ? `${view.choice}:${answer?.launchMode}` : waiting ? "reading" : "readFailed"}
      className={SECTION_CLASS}
    >
      <h3 id={headingId} className={SETTINGS_EYEBROW_CLASS}>{CHAT_SERVER_LABEL}</h3>
      <ChatServerChoice
        value={view?.choice ?? "builtIn"}
        reading={answer === null}
        overriddenBy={view?.overriddenBy ?? null}
      />
      <ChatServerStatusLine
        line={line}
        focusRef={lineRef}
        checkAgain={view?.checkAgain ?? false}
        retry={readFailed}
      />
      {view?.warnings.map((warning) => (
        <ChatServerNotice key={warning} testId="chat-server-warning" text={warning} tone="warning" className="mt-2" />
      ))}
      {view?.connectForm ? <ChatServerConnectForm onConnected={() => lineRef.current?.focus()} /> : null}
      {view?.disconnect ? <ChatServerDisconnect onDisconnected={() => noticeRef.current?.focus()} /> : null}
      <ChatServerNotice
        focusRef={noticeRef}
        testId="chat-server-after-disconnect"
        text={notice ?? ""}
        tone="success"
        className="mt-2"
      />
    </section>
  );
}
