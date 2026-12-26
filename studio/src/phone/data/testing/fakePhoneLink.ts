/** A Mac that answers from memory, whose live stream the test plays by hand. */
import type { RunHoldingPayload } from "../../../features/agents/status/types";
import type { PhoneConversationsQuery } from "../generated/phoneConversations.documents";
import type { PhoneTicketFieldsFragment } from "../generated/phoneTickets.documents";
import type { PairedMac, PhoneLink } from "../../link/phoneLink";
import {
  sampleId,
  sampleLinks,
  sampleProjectOpen,
  sampleTicket,
  sampleWorkItem,
} from "./sampleProject";

export const SAMPLE_MAC: PairedMac = {
  address: "http://127.0.0.1:45210",
  macId: "mac-1",
  macName: "Sample Mac",
};

const AT = "2026-08-22T10:06:00Z";

export interface FakeStream {
  readonly afterCursor: number | null;
  readonly closed: boolean;
  snapshot(...runs: RunHoldingPayload[]): void;
  caughtUp(cursor?: number): void;
  resetRequired(cursor: number): void;
  event(cursor: number, kind: string, payload: Record<string, unknown>, workItemId?: string): void;
  /** The network drops it. */
  end(): void;
}

/** Thrown by an answer, it is the Mac's GraphQL refusal with that stable code. */
export class MacRefusal extends Error {
  constructor(readonly code: string) {
    super(code);
  }
}

type Answer = (variables: Record<string, unknown>) => unknown;

export class FakeMac {
  tickets: PhoneTicketFieldsFragment[] = [sampleTicket(1)];
  conversations: PhoneConversationsQuery["conversations"] = [];
  descriptions = new Map<string, string>();
  project = sampleProjectOpen();
  links = sampleLinks();
  /** The value of the person's saved launch choices, as the Mac stores it. */
  launchChoices: unknown = {};
  readonly streams: FakeStream[] = [];
  /** Every GraphQL call, in order. */
  readonly calls: { readonly name: string; readonly variables: Record<string, unknown> }[] = [];
  readonly posts: { readonly path: string; readonly body: unknown }[] = [];
  readonly gets: string[] = [];
  forgotten = 0;
  /** While set, nothing gets through and every call rejects with it. */
  failure: unknown = null;
  onGet: (path: string) => unknown = () => { throw new Error("No chat was set up."); };
  onPost: (path: string, body: unknown) => unknown = () => ({});

  /** Answers by operation name; replace one to refuse or to throw. */
  readonly answers: Record<string, Answer> = {
    WorkTrackerProjects: () => ({
      projects: { ...this.project.project },
    }),
    WorkTrackerProjectOpen: () => this.project,
    LoadModuleLinks: () => this.links,
    LoadLaunchChoices: () => ({
      launch_choice_setting: {
        __typename: "AppSetting", scope: "person", key: "launch_choices",
        value: this.launchChoices, updated_at: "2026-08-22T10:00:00Z",
      },
    }),
    PhoneConversations: () => ({ conversations: this.conversations }),
    PhoneTickets: () => ({ tickets: { __typename: "Connection", nodes: this.tickets } }),
    WorkTrackerWorkItem: ({ id }) => ({
      work_item: {
        __typename: "Connection",
        nodes: this.tickets.filter((ticket) => ticket.id === id)
          .map((ticket) => sampleWorkItem(ticket, this.descriptions.get(ticket.id) ?? "")),
      },
    }),
  };

  get stream(): FakeStream {
    const stream = this.streams.at(-1);
    if (!stream) throw new Error("The phone has not connected.");
    return stream;
  }

  count(name: string): number {
    return this.calls.filter((call) => call.name === name).length;
  }

  readonly link: PhoneLink = {
    paired: async () => SAMPLE_MAC,
    pair: async () => SAMPLE_MAC,
    forget: async () => { this.forgotten += 1; },
    documentUrl: (documentId, path) => `fake-mac://${documentId}/${path}`,
    get: async <T>(path: string) => {
      this.gets.push(path);
      if (this.failure) throw this.failure;
      return this.onGet(path) as T;
    },
    post: async <T>(path: string, body: unknown) => {
      this.posts.push({ path, body });
      if (this.failure) throw this.failure;
      return this.onPost(path, body) as T;
    },
    graphQl: {
      graphql_execute: async (requestJson) => {
        const { operationName: name, variables } = JSON.parse(requestJson);
        this.calls.push({ name, variables });
        if (this.failure) throw this.failure;
        const answer = this.answers[name];
        if (!answer) throw new Error(`No answer was set up for ${name}.`);
        try {
          return JSON.stringify({ data: await answer(variables) });
        } catch (error) {
          if (!(error instanceof MacRefusal)) throw error;
          return JSON.stringify({
            errors: [{ message: "Refused.", extensions: { code: error.code } }],
          });
        }
      },
      graphql_subscribe: async (_id, requestJson, onEvent) => {
        if (this.failure) throw this.failure;
        this.streams.push(this.openStream(JSON.parse(requestJson).variables.afterCursor, onEvent));
        return JSON.stringify({ type: "accepted" });
      },
      graphql_unsubscribe: async () => true,
    },
  };

  private openStream(afterCursor: number | null, onEvent: (frame: string) => void): FakeStream {
    let closed = false;
    const project_id = sampleId("project", 1);
    const send = (frame: Record<string, unknown>) =>
      onEvent(JSON.stringify({ type: "next", payload: { data: { run_status_stream: frame } } }));
    return {
      afterCursor,
      get closed() { return closed; },
      snapshot: (...runs) => send({
        __typename: "RunStatusSnapshot", project_id, cursor: 1, at: AT, runs, automation_attempts: [],
      }),
      caughtUp: (cursor = 1) => send({ __typename: "RunStatusCaughtUp", project_id, cursor }),
      resetRequired: (cursor) =>
        send({ __typename: "RunStatusResetRequired", project_id, cursor, reason: "compacted" }),
      event: (cursor, event_kind, payload, workItemId) => send({
        __typename: "RunStatusEvent",
        project_id,
        cursor,
        event_id: `event-${cursor}`,
        event_kind,
        payload_version: 1,
        subject_kind: null,
        subject_id: null,
        agent_run_id: null,
        automation_attempt_id: null,
        work_item_id: workItemId ?? null,
        payload,
        committed_at: AT,
      }),
      end() {
        closed = true;
        onEvent(JSON.stringify({ type: "complete" }));
      },
    };
  }
}
