import { describe, expect, it } from "vitest";

import { launchFailureMessage } from "../../features/agents/terminal/internal/launchFailure";
import { FoundationGraphQlError, foundationDomainErrorCode } from "../../shared/apollo/errorLink";
import { graphQlMutationError } from "../../shared/api/graphqlError";


describe("launchFailureMessage", () => {
  const guidance = "To run agent work, activate a provider in Settings > Model configuration. "
    + "You can keep planning without one.";

  it("shows planning guidance for known zero-provider refusals", () => {
    expect(launchFailureMessage({ body: { code: "no_activated_providers" } }))
      .toBe(guidance);
    expect(launchFailureMessage({ body: { detail: "No activated providers." } }))
      .toBe(guidance);
    expect(launchFailureMessage(new Error("No activated providers are configured.")))
      .toBe(guidance);
    expect(launchFailureMessage(new Error(
      "no_activated_providers: No activated providers are configured.",
    ))).toBe(guidance);
  });

  it("translates bare rejection codes returned by desktop launches", () => {
    expect(launchFailureMessage("no_activated_providers")).toBe(guidance);
    expect(launchFailureMessage("provider_not_activated"))
      .toContain("this launch configuration names a provider that is deactivated");
  });

  it("keeps inactive binding and missing default refusals specific", () => {
    expect(launchFailureMessage({ body: { code: "provider_not_activated" } }))
      .toContain("this launch configuration names a provider that is deactivated");
    expect(launchFailureMessage(new Error(
      "Choose a default model in Settings before starting a conversation.",
    ))).toBe("Choose a default model in Settings before starting a conversation.");
    expect(launchFailureMessage(new Error("module_folder_unusable")))
      .toBe(launchFailureMessage("module_folder_unusable"));
    expect(launchFailureMessage("module_folder_unusable"))
      .toBe("The module's folder is missing or cannot be used. Check its folder, then try again.");
    expect(launchFailureMessage({ body: { code: "chat_folder_not_a_checkout" } }))
      .toBe("Chat runs need a git checkout for this ticket.");
  });

  it("shows the backend launch message when the control plane supplies one", () => {
    expect(
      launchFailureMessage({
        body: {
          detail: {
            error: "launch_unavailable",
            message: "new-session failed: tmux server exited",
          },
        },
      }),
    ).toBe("Launch unavailable: new-session failed: tmux server exited");
  });

  it("renders every actionable required-skill rejection field", () => {
    expect(
      launchFailureMessage({
        body: {
          code: "required_skill_unavailable",
          provider: "claude",
          skill: "grilling",
          reason: "collision",
          detail: "A different provider-visible skill already reserves 'grilling'.",
          remediation: "Rename the provider-visible skill, then retry.",
          retryable: false,
        },
      }),
    ).toBe(
      "Required skill 'grilling' is unavailable for claude (collision): "
        + "A different provider-visible skill already reserves 'grilling'. "
        + "Next action: Rename the provider-visible skill, then retry.",
    );
  });

  it("reads the flat error code returned by execution endpoints", () => {
    expect(
      launchFailureMessage({
        body: {
          detail: "no_profile_selected",
          code: "no_profile_selected",
        },
      }),
    ).toBe("Select a Studio launch profile before trying again.");
  });

  it("translates the previous-agent refusal into a retry remedy", () => {
    expect(
      launchFailureMessage({ body: { detail: "previous_agent_not_ended" } }),
    ).toBe(
      "The previous agent could not be ended. Close its terminal session, "
        + "then try again.",
    );
  });

  it("shows the GraphQL error message when the refusal carries no domain code", () => {
    let refused: unknown;
    try {
      graphQlMutationError(new FoundationGraphQlError("unknown", "forced launch recovery failure"));
    } catch (error) {
      refused = error;
    }
    expect(launchFailureMessage(refused)).toBe("forced launch recovery failure");
  });

  it("preserves the closed-ticket refusal through the GraphQL mutation adapter", () => {
    expect.assertions(2);
    const code = foundationDomainErrorCode("ticket_closed");
    expect(code).toBe("ticket_closed");
    try {
      graphQlMutationError(new FoundationGraphQlError(code, "Closed"));
    } catch (error) {
      expect(launchFailureMessage(error))
        .toBe("This ticket is closed. Move it to an open state to start an agent.");
    }
  });

  it("reads a host's start failure in words that name neither host (S6 review #7)", () => {
    const reason = launchFailureMessage("terminal_runtime_start_failed");
    expect(reason).not.toContain("terminal_runtime_start_failed");
    expect(reason).not.toMatch(/terminal|chat/i);
    expect(launchFailureMessage("chat_launch_rejected")).not.toContain("chat_launch_rejected");
    expect(launchFailureMessage("chat_launch_failed")).not.toContain("chat_launch_failed");
    expect(launchFailureMessage("prompt_delivery_failed")).not.toContain("prompt_delivery_failed");
  });

  it("keeps a host's start failure code through the GraphQL foundation", () => {
    for (const code of [
      "terminal_runtime_start_failed",
      "chat_launch_rejected",
      "chat_launch_failed",
      "prompt_delivery_failed",
    ]) {
      expect(foundationDomainErrorCode(code)).toBe(code);
    }
  });
});
