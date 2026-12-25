import type { GraphQlTransportProxy } from "../graphql-foundation/generated/taurpc";
import type {
  RuntimeStartupConfiguration,
  ServiceHealthListener,
  StudioRuntime,
} from "./contract";
import { executeGraphQlTransport } from "./graphQlTransport";
import { inertLaunchkeyRuntime } from "./launchkey";

/** For the desktop's own abilities: shared code that asks for one is wrong to. */
async function onlyOnTheMac(): Promise<never> {
  throw new Error("This is available only in Ticketry on the Mac.");
}

/**
 * The phone app's side of the shared runtime boundary: board data over the
 * phone link, live updates and documents over the same link, and nothing native.
 */
export function createPhoneRuntime(
  link: {
    readonly graphQl: GraphQlTransportProxy;
    documentUrl(documentId: string, path: string): string;
  },
): StudioRuntime {
  const startup: RuntimeStartupConfiguration = Object.freeze({
    runtimeInstance: `phone-${crypto.randomUUID()}`,
    serviceHealth: Object.freeze({
      state: "ready",
      service: "phone-link",
      message: null,
      logPointer: null,
    }),
    initialNotices: Object.freeze([]),
  });
  // One stable factory: the shared Apollo client replaces its cache when this
  // function changes.
  const graphQlTransport = () => link.graphQl;
  const request: StudioRuntime["readWorkTracker"] = (routes) =>
    routes.graphQl((document, variables) =>
      executeGraphQlTransport(document, variables, graphQlTransport));

  return Object.freeze({
    platform: "phone" as const,
    capabilities: Object.freeze({
      statusFeed: true,
      nativeLifecycle: false,
      serviceSupervision: false,
      nativeTerminal: false,
      nativeFolderPicker: false,
      appUpdates: false,
    }),
    graphQlTransport,
    readWorkTracker: request,
    writeWorkTracker: request,
    readSettings: request,
    writeSettings: request,
    statusStream: () => graphQlTransport,
    launchkey: inertLaunchkeyRuntime,
    appUpdates: Object.freeze({
      check: onlyOnTheMac,
      downloadAndInstall: onlyOnTheMac,
      restart: onlyOnTheMac,
      subscribeProgress: () => () => {},
    }),
    documentUrl: (documentId: string, path: string) => link.documentUrl(documentId, path),
    attachmentUrl: (attachmentId: string) => link.documentUrl("attachments", attachmentId),
    pickFolder: async () => null,
    retryServices: onlyOnTheMac,
    startup: () => startup,
    subscribeServiceHealth: (listener: ServiceHealthListener) => {
      listener(startup.serviceHealth);
      return () => {};
    },
    subscribeUserNotices: () => () => {},
  });
}
