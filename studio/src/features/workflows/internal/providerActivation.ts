import { CONFIGURABLE_PROVIDERS } from "../launchBindingValidation";
import type {
  ConfigurableProvider,
  ProviderCapabilities,
} from "../../../shared/api/types";

/** The launch default's provider must stay active until it is repointed. */
export function providerDeactivationBlock(
  provider: ConfigurableProvider,
  active: boolean,
  launchDefaultProvider: string,
): string | null {
  return !active && launchDefaultProvider === provider
    ? `Repoint the launch default before deactivating ${provider}.`
    : null;
}

export function withProviderActivation(
  current: ConfigurableProvider[],
  provider: ConfigurableProvider,
  active: boolean,
): ConfigurableProvider[] {
  return active
    ? [...current.filter((candidate) => candidate !== provider), provider]
    : current.filter((candidate) => candidate !== provider);
}

export function activatedProviderCapabilities(
  activated: ConfigurableProvider[],
  configurableCapabilities: ProviderCapabilities[],
): ProviderCapabilities[] {
  return CONFIGURABLE_PROVIDERS.filter((provider) => activated.includes(provider))
    .map((provider) =>
      configurableCapabilities.find(
        (capability) => capability.agent === provider,
      ))
    .filter((capability): capability is ProviderCapabilities => Boolean(capability));
}
