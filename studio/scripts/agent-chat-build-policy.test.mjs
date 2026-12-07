import assert from "node:assert/strict";
import test from "node:test";

import {
  agentChatDescription,
  agentChatFeatureArguments,
  agentChatPageEnvironment,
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

test("TICKETRY_AGENT_CHAT=1 builds agent-chat-dev and tells the page", () => {
  const environment = { TICKETRY_AGENT_CHAT: "1" };
  assert.equal(agentChatDescription(environment), "Agent chat: on");
  assert.deepEqual(devArguments(environment), [
    "/cli/tauri.js", "dev", "--no-watch", "--features", "agent-chat-dev", "--config", "{}",
  ]);
  assert.equal(devEnvironment(environment).VITE_TICKETRY_AGENT_CHAT, "1");
  assert.deepEqual(desktopAcceptanceFeatureArguments(environment), [
    "--features", "desktop-acceptance,agent-chat-dev",
  ]);
});

test("agent chat composes with the Core edition feature", () => {
  const environment = { TICKETRY_AGENT_CHAT: "1", TICKETRY_EDITION: "core" };
  assert.deepEqual(devArguments(environment).slice(3, 5), ["--features", "agent-chat-dev,edition-core"]);
  assert.deepEqual(desktopAcceptanceFeatureArguments(environment), [
    "--features", "desktop-acceptance,agent-chat-dev,edition-core",
  ]);
});
