/** Has the Mac let its agents work in a worktree whose folder the person said they trust. */
import { failureMessage, isRefusal } from "../../../data/actions/refusalMessages";
import type { PhoneLink } from "../../../link/phoneLink";
import { phoneLinkFailure } from "../../../link/phoneLinkFailure";
import { agentName } from "../../../parts/agentName";
import type { GitAnswer } from "./gitAction";

interface Untrusted {
  readonly provider: string;
  /** It was told no before, which only its own settings can take back. */
  readonly denied: boolean;
  readonly message: string;
}

const why = ({ provider, denied, message }: Untrusted) => denied
  ? `${agentName(provider)} is set not to trust it. Change that in ${agentName(provider)} on your Mac.`
  : `${agentName(provider)}: ${message}`;

/** Asking again changes nothing for an agent that trusts it already. Throws when the Mac is silent. */
export async function trustWorktree(link: PhoneLink, ticketId: string): Promise<GitAnswer> {
  try {
    const { untrusted } = await link.post<{ untrusted: readonly Untrusted[] }>(
      `/worktrees/${encodeURIComponent(ticketId)}/trust`, {},
    );
    return untrusted.length === 0 ? { kind: "done" } : { kind: "untrusted", message: untrusted.map(why).join(" ") };
  } catch (error) {
    if (!isRefusal(error)) throw error;
    // A Mac from before this could be asked has no such call.
    const isOldMac = phoneLinkFailure(error)?.reason === "not_found";
    return { kind: "untrusted", message: isOldMac ? "Update Ticketry on your Mac." : failureMessage(error) };
  }
}
