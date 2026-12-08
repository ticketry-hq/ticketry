/**
 * The words for a chat start that failed where the chat may already exist:
 * shown in place, or by `notifyConversationLaunchUnconfirmed` once the
 * composer has closed.
 */
export function chatMayHaveStartedMessage(reason: string): string {
  const said = reason.trim();
  const sentence = /[.!?]$/.test(said) ? said : `${said}.`;
  return `${sentence} The chat may still have started: check Conversations before starting it again.`;
}
