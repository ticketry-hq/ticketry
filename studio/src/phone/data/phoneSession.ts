/**
 * One paired Mac, followed for as long as the app is open: the runtime its
 * reads go through, the live connection, and the board saved for next time.
 */
import { initializeStudioRuntime, studioRuntime } from "../../runtime";
import type { StudioRuntime } from "../../runtime/contract";
import { createPhoneRuntime } from "../../runtime/phoneRuntime";
import { resetStudioApolloClient } from "../../shared/apollo/client";
import { createApolloStore } from "../../shared/apollo/localState";
import type { PairedMac, PhoneLink } from "../link/phoneLink";
import { phoneLinkFailure } from "../link/phoneLinkFailure";
import {
  findProject,
  hasConversationRow,
  loadCatalog,
  loadConversations,
  loadTickets,
} from "./board/boardQueries";
import { createBoardFeed } from "./live/boardFeed";
import { createChangeSignal, type ChangeSignal } from "./live/changeSignal";
import { createLiveConnection } from "./live/liveConnection";
import type { Connection } from "./phoneData";
import { forgetBoard, restoreBoard, saveBoard } from "./savedBoard";

/** A burst of changes is written to the phone once. */
const SAVE_DELAY_MS = 2_000;

interface PhoneSessionState {
  readonly connection: Connection;
  /** The project on screen, once known. */
  readonly projectId: string | null;
  /** Why the board could not be read, when the Mac did answer. */
  readonly loadFailure: string | null;
}

const NOTHING_KNOWN: PhoneSessionState = {
  connection: { state: "connecting" },
  projectId: null,
  loadFailure: null,
};

export const usePhoneSession = createApolloStore<PhoneSessionState>(
  "phone-session",
  () => NOTHING_KNOWN,
);

export interface PhoneSession {
  /** Connects until the returned function is called. */
  start(): () => void;
  retry(): void;
  reloadTickets(): Promise<void>;
  reloadConversations(): Promise<void>;
  /** By ticket id: its details may be out of date. */
  readonly ticketChanges: ChangeSignal;
  /** By ticket id: its documents or attachments may be others by now. */
  readonly fileChanges: ChangeSignal;
  /** By run id: its chat may have more to say. */
  readonly runChanges: ChangeSignal;
  /** The board on screen changed; keep it for the next start. */
  boardChanged(): void;
  /** Forgets this Mac: its sign-in and everything read from it. */
  forget(): Promise<void>;
}

// The shared Apollo client is replaced, and its cache dropped, when the
// runtime's transport changes, so one link keeps one runtime.
const runtimes = new WeakMap<PhoneLink, StudioRuntime>();

function installRuntime(link: PhoneLink): void {
  const runtime = runtimes.get(link) ?? createPhoneRuntime(link);
  runtimes.set(link, runtime);
  if (studioRuntime() !== runtime) initializeStudioRuntime(runtime);
}

export function createPhoneSession(link: PhoneLink, mac: PairedMac): PhoneSession {
  installRuntime(link);
  const saved = restoreBoard(mac.macId);
  usePhoneSession.setState({ ...NOTHING_KNOWN, projectId: saved?.projectId ?? null });

  const ticketChanges = createChangeSignal();
  const fileChanges = createChangeSignal();
  const runChanges = createChangeSignal();
  let saveTimer: ReturnType<typeof setTimeout> | null = null;

  const save = () => {
    if (saveTimer) clearTimeout(saveTimer);
    saveTimer = null;
    const { connection, projectId } = usePhoneSession.getState();
    // An offline board is as old as the drop, so saving it would lie about its age.
    if (connection.state === "live" && projectId) saveBoard(mac.macId, projectId);
  };

  /** A board the Mac refused to read; a lost connection says so for itself. */
  const explained = (load: (projectId: string) => Promise<void>) => async (projectId: string) => {
    try {
      await load(projectId);
    } catch (error) {
      if (!phoneLinkFailure(error)) {
        usePhoneSession.setState({ loadFailure: "Ticketry on your Mac could not read the board." });
      }
      throw error;
    }
  };

  const feed = createBoardFeed({
    loadTickets: explained(loadTickets),
    loadConversations: explained(loadConversations),
    hasConversationRow,
    loadCatalog: explained(loadCatalog),
    onTicketChanged: ticketChanges.emit,
    onFilesChanged: fileChanges.emit,
    onRunChanged: runChanges.emit,
  });

  const connection = createLiveConnection({
    createProxy: () => link.graphQl,
    feed,
    lastLiveAt: saved?.liveAt ?? null,
    async findProject() {
      const projectId = await findProject(saved?.projectId ?? null);
      if (!projectId) {
        usePhoneSession.setState({
          loadFailure: "Ticketry on your Mac has no project yet. Create one there first.",
        });
        throw new Error("The Mac has no project.");
      }
      usePhoneSession.setState({ projectId });
      return projectId;
    },
    onChange: (next) => usePhoneSession.setState({ connection: next }),
  });

  // The phone may end a hidden app without another word.
  const onHidden = () => {
    if (document.visibilityState === "hidden") save();
  };

  const stop = () => {
    document.removeEventListener("visibilitychange", onHidden);
    connection.stop();
    if (saveTimer) clearTimeout(saveTimer);
    saveTimer = null;
  };

  return {
    start() {
      document.addEventListener("visibilitychange", onHidden);
      connection.start();
      return stop;
    },
    retry() {
      usePhoneSession.setState({ loadFailure: null });
      connection.retry();
      ticketChanges.emitAll();
      fileChanges.emitAll();
      runChanges.emitAll();
    },
    reloadTickets: () => feed.reloadTickets(),
    reloadConversations: () => feed.reloadConversations(),
    ticketChanges,
    fileChanges,
    runChanges,
    boardChanged() {
      saveTimer ??= setTimeout(save, SAVE_DELAY_MS);
    },
    async forget() {
      await link.forget();
      stop();
      forgetBoard(mac.macId);
      await resetStudioApolloClient();
      usePhoneSession.setState(NOTHING_KNOWN);
    },
  };
}
