import assert from "node:assert/strict";
import test from "node:test";

import {
  agentChatDescription,
  agentChatFeatureArguments,
  agentChatEnabled,
  agentChatPageEnvironment,
  releaseAgentChatEnvironment,
} from "./agent-chat-build-policy.mjs";
import { desktopAcceptanceFeatureArguments } from "./desktop-acceptance-build.mjs";
import { buildTauriDevArguments, createDesktopDevEnvironment } from "./desktop-dev-launch-plan.mjs";
import { resolveEditionBuild } from "./edition-build-policy.mjs";

const devArguments = (environment) => buildTauriDevArguments({
  tauriCli: "/cli/tauri.js",
  config: "{}",
  editionBuild: resolveEditionBuild(environment),
});

const devEnvironment = (environment) => createDesktopDevEnvironment({
  editionBuild: resolveEditionBuild(environment),
  dataDirectory: "/tmp/profile",
  logPath: "/tmp/ticketry.log",
  startupTraceId: "startup-1",
  tmuxSocket: "muxed-dev-0123456789abcdef",
  temporarySqlite: false,
});

test("agent chat is off unless TICKETRY_AGENT_CHAT is exactly 1", () => {
  for (const environment of [{}, { TICKETRY_AGENT_CHAT: "0" }, { TICKETRY_AGENT_CHAT: "true" }]) {
    assert.deepEqual(agentChatFeatureArguments(environment), []);
    assert.deepEqual(agentChatPageEnvironment(environment), {});
    assert.equal(agentChatDescription(environment), undefined);
    assert.deepEqual(devArguments(environment), ["/cli/tauri.js", "dev", "--no-watch", "--config", "{}"]);
    assert.equal(devEnvironment(environment).VITE_TICKETRY_AGENT_CHAT, undefined);
    assert.deepEqual(desktopAcceptanceFeatureArguments(environment), ["--features", "desktop-acceptance"]);
  }
});

test("TICKETRY_AGENT_CHAT=1 builds agent-chat and tells the page", () => {
  const environment = { TICKETRY_AGENT_CHAT: "1" };
  assert.equal(agentChatDescription(environment), "Agent chat: on");
  assert.deepEqual(devArguments(environment), [
    "/cli/tauri.js", "dev", "--no-watch", "--features", "agent-chat", "--config", "{}",
  ]);
  assert.equal(devEnvironment(environment).VITE_TICKETRY_AGENT_CHAT, "1");
  assert.deepEqual(desktopAcceptanceFeatureArguments(environment), [
    "--features", "desktop-acceptance,agent-chat",
  ]);
});

test("agent chat composes with the Core edition feature", () => {
  const environment = { TICKETRY_AGENT_CHAT: "1", TICKETRY_EDITION: "core" };
  assert.deepEqual(devArguments(environment).slice(3, 5), ["--features", "agent-chat,edition-core"]);
  assert.deepEqual(desktopAcceptanceFeatureArguments(environment), [
    "--features", "desktop-acceptance,agent-chat,edition-core",
  ]);
});

test("development builds stay opt-in: unset is off, 1 is on", () => {
  assert.equal(agentChatEnabled({}), false);
  assert.equal(agentChatEnabled({ TICKETRY_AGENT_CHAT: "1" }), true);
});

test("a release build has chat unless TICKETRY_AGENT_CHAT=0", () => {
  for (const environment of [{ HOME: "/h" }, { HOME: "/h", TICKETRY_AGENT_CHAT: "1" }]) {
    const release = releaseAgentChatEnvironment(environment);
    assert.deepEqual(release, { HOME: "/h", TICKETRY_AGENT_CHAT: "1" });
    assert.notEqual(release, environment, "a copy");
    assert.deepEqual(agentChatFeatureArguments(release), ["agent-chat"]);
  }
  const off = releaseAgentChatEnvironment({ HOME: "/h", TICKETRY_AGENT_CHAT: "0" });
  assert.deepEqual(off, { HOME: "/h" });
  assert.deepEqual(agentChatFeatureArguments(off), []);
  assert.throws(() => releaseAgentChatEnvironment({ TICKETRY_AGENT_CHAT: "yes" }), /unset, 1 or 0/);
});
