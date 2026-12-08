/**
 * Chat refusals of a ticket launch (D-10, D-31): what they say and the way
 * out each offers, for the Run item, Run now and the launch-failure chicklet.
 * See docs/feature-map/ticket-chat-runs.md.
 */
export {
  chatRefusalFor,
  isChatRefusalCode,
  launchRefusalCode,
  LIVE_CHAT_INCUMBENT_MESSAGE,
  type ChatRefusal,
  type ChatRefusalAction,
} from "./chatRefusal";
export {
  chatRefusalToastActions,
  END_PREVIOUS_CHAT_RUN,
  endPreviousChatRun,
  launchedOnChat,
  PREVIOUS_CHAT_RUN_ENDED,
  toastLaunchRefusal,
  type ChatRefusalHandlers,
} from "./chatRefusalToast";
export { liveChatRunOn } from "./liveChatIncumbent";
