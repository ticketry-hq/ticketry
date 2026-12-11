import type { ChatDevice, ChatServerMode } from "../../../runtime/chatServerPayload";
import { CHAT_SERVER_OPTIONS, SERVER_COPY } from "./chatServerCopy";
import type { ServerLine } from "./chatServerView";

export function chatDeviceLabel(kind: ChatServerMode): string {
  return CHAT_SERVER_OPTIONS.find((option) => option.value === kind)?.label ?? kind;
}

export function namedChatDevice(kind: ChatServerMode, environmentId?: string | null): string {
  const label = chatDeviceLabel(kind);
  return kind === "attached" && environmentId ? `${label} · ${environmentId.slice(-8)}` : label;
}

export function chatDeviceRows(
  devices: readonly ChatDevice[],
  defaultKind: ChatServerMode,
  defaultId?: string | null,
) {
  const attachedCount = devices.filter((device) => device.kind === "attached" && device.environmentId).length;
  return devices.map((device) => ({
    device,
    label: namedChatDevice(device.kind, attachedCount > 1 ? device.environmentId : null),
    key: device.environmentId ?? device.kind,
    isDefault: device.kind === defaultKind && (!defaultId || device.environmentId === defaultId),
  }));
}

export function chatDeviceStatus(device: ChatDevice): ServerLine {
  if (device.kind === "attached") {
    if (!device.connection) return { text: "Not connected", tone: "neutral" };
    if (device.status.reason === "signInExpired") return { text: SERVER_COPY.signInExpired, tone: "error" };
    if (device.status.reason === "serverChanged") return { text: SERVER_COPY.serverChanged, tone: "error" };
    if (device.status.state === "unreachable") return { text: SERVER_COPY.notRunning, tone: "warning" };
    if (device.status.state === "ready") return { text: `Connected · T3 Code ${device.connection.serverVersion}`, tone: "success" };
  }
  switch (device.status.state) {
    case "ready": return { text: "Ready", tone: "success" };
    case "starting": return { text: "Starting…", tone: "neutral" };
    case "off": return { text: "Off", tone: "neutral" };
    case "unknown": return { text: "Checking device…", tone: "neutral" };
    default: return { text: "Unavailable", tone: "warning" };
  }
}
