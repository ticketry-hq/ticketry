import type { ChatDevice } from "../../../runtime/chatServerPayload";
import { chatDeviceRows, chatDeviceStatus, namedChatDevice } from "./chatDevicePresentation";
import { chatServerStore, useChatServerAnswer } from "./chatServerStore";

export interface ChatDeviceChoice {
  readonly key: string;
  readonly label: string;
  readonly environmentId: string | null;
  readonly isDefault: boolean;
  readonly unavailable: string | null;
}

export interface ChatDeviceChoices {
  readonly defaultDevice: ChatDeviceChoice;
  readonly options: readonly ChatDeviceChoice[];
}

export function chatDeviceChoices(
  devices: readonly ChatDevice[],
  defaultKind: ChatDevice["kind"],
  defaultId?: string | null,
): ChatDeviceChoices {
  const options = chatDeviceRows(devices, defaultKind, defaultId)
    .filter(({ device, isDefault }) => isDefault || device.environmentId !== null)
    .map(({ device, key, label, isDefault }) => ({
      key,
      label,
      environmentId: device.environmentId,
      isDefault,
      unavailable: device.status.state === "ready" && device.environmentId !== null
        ? null : chatDeviceStatus(device).text,
    }));
  const defaultDevice = options.find((option) => option.isDefault);
  if (defaultDevice) return { defaultDevice, options };
  const disconnected = {
    key: defaultId ?? `default-${defaultKind}`,
    label: namedChatDevice(defaultKind, defaultId),
    environmentId: null,
    isDefault: true,
    unavailable: "Default chat device is disconnected",
  };
  return { defaultDevice: disconnected, options: [...options, disconnected] };
}

export function useChatDeviceChoices(): ChatDeviceChoices | null {
  const answer = useChatServerAnswer();
  return answer?.environments && answer.defaultChatDevice
    ? chatDeviceChoices(answer.environments, answer.defaultChatDevice, answer.defaultEnvironmentId)
    : null;
}

export function nameChatDevices(devices: ChatDeviceChoices): boolean {
  return devices.options.filter((option) => option.environmentId !== null).length > 1
    || (devices.defaultDevice.unavailable !== null && devices.options.some((option) => !option.unavailable));
}

/** Latest named destination for a launch refusal. */
export function chatDeviceRefusalMessage(environmentId?: string): string | undefined {
  const { answer } = chatServerStore.getState();
  if (!answer?.environments || !answer.defaultChatDevice) return undefined;
  const devices = chatDeviceChoices(answer.environments, answer.defaultChatDevice, answer.defaultEnvironmentId);
  const device = environmentId
    ? devices.options.find((option) => option.environmentId === environmentId)
    : devices.defaultDevice;
  return device
    ? `${device.label}: ${device.unavailable ?? "Chat device is unavailable."}`
    : "The selected chat device is unavailable.";
}
