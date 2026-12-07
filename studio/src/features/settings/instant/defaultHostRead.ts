import { studioApolloClient } from "../../../shared/apollo/client";
import { LoadInstantLaunchSettingDocument } from "../generated/instantLaunch.documents";
import { decodeInstantLaunchSettings, type DefaultHost } from "../instantLaunchSettings";

/**
 * The saved default host for an entry that starts a Conversation without the
 * composer. It reads through the Apollo cache, so after Settings or the
 * composer has loaded the setting it answers at once. A failed read is a
 * terminal: it is the host every build has, and nothing launches in a chat
 * the person did not choose.
 */
export async function readDefaultHost(): Promise<DefaultHost> {
  try {
    const { data } = await studioApolloClient().query({
      query: LoadInstantLaunchSettingDocument,
    });
    return decodeInstantLaunchSettings(data?.instant_launch_setting?.value).defaultHost;
  } catch {
    return "terminal";
  }
}
