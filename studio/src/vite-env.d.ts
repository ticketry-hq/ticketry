/// <reference types="vite/client" />

interface ImportMetaEnv {
  /** Rust GraphQL development adapter; defaults to /graphql. */
  readonly VITE_GRAPHQL_API?: string;
  /** "1" when built with TICKETRY_AGENT_CHAT=1: allows the chat tab gate in production builds. */
  readonly VITE_TICKETRY_AGENT_CHAT?: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}
