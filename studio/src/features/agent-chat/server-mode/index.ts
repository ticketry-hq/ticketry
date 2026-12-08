/**
 * Settings > Conversations "Chat server" (Phase 6): the choice between
 * Ticketry's built-in T3 server and the person's own T3 Code, its connect
 * form and Disconnect. See docs/plans/2026-12-09-t3-attached-server-plan.md
 * section 8.
 */
export { ChatServerBlock } from "./ChatServerBlock";
export { chatServerSwitchPendingNow, useChatServerLaunchMode } from "./chatServerStore";
export { SERVER_COPY } from "./chatServerCopy";
