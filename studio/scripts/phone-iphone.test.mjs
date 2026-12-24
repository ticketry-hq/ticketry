import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";

import { studioRoot } from "./phone-dev.mjs";
import { connectedPhones, iphoneBuildCommands, macAddress, teamOf } from "./phone-iphone.mjs";

test("the phone is told this Mac's own Tailscale address, on the port Settings serves", () => {
  const address = macAddress(JSON.stringify({ Self: { DNSName: "desk.example.ts.net." } }));
  const shown = readFileSync(path.join(studioRoot, "src/features/phone-link/tailscaleAddress.ts"), "utf8");
  const port = shown.match(/TAILSCALE_HTTPS_PORT = (\d+)/)[1];
  assert.equal(address, `https://desk.example.ts.net:${port}`);
  assert.equal(macAddress(JSON.stringify({ Self: { DNSName: "" } })), null);
});

test("only a real, paired iPhone that can be reached is installed on", () => {
  const device = (identifier, hardware, connection) => ({
    identifier,
    deviceProperties: { name: identifier },
    hardwareProperties: { platform: "iOS", reality: "physical", ...hardware },
    connectionProperties: { pairingState: "paired", tunnelState: "disconnected", ...connection },
  });
  const listed = { result: { devices: [
    device("watch", { platform: "watchOS" }),
    device("simulator", { reality: "virtual" }),
    device("unpaired", {}, { pairingState: "unpaired" }),
    device("away", {}, { tunnelState: "unavailable" }),
    device("mine"),
  ] } };
  assert.deepEqual(connectedPhones(JSON.stringify(listed)), [{ id: "mine", name: "mine" }]);
  assert.deepEqual(connectedPhones("{}"), []);
});

test("the signing team comes from the certificate, and without one nothing is signed", () => {
  assert.equal(teamOf("subject=UID=X, CN=Apple Development: A (AAAAAAAAAA), OU=BBBBBBBBBB, O=A, C=US"), "BBBBBBBBBB");
  assert.equal(teamOf("subject= /CN=other"), null);
  const signing = (team) => iphoneBuildCommands({ project: "/p", team }).at(-1).join(" ");
  assert.match(signing(null), /CODE_SIGNING_ALLOWED=NO/);
  assert.match(signing("BBBBBBBBBB"), /DEVELOPMENT_TEAM=BBBBBBBBBB/);
  assert.doesNotMatch(signing("BBBBBBBBBB"), /CODE_SIGNING_ALLOWED/);
});

test("nothing in the build asks for Xcode's simulator download", () => {
  const project = readFileSync(path.join(studioRoot, "src-tauri/crates/app/ticketry-phone/iphone/project.yml"), "utf8");
  assert.doesNotMatch(project.replaceAll(/^\s*#.*$/gm, ""), /xcassets|storyboard/);
  const commands = iphoneBuildCommands({ project: "/p", team: null });
  assert.deepEqual(commands.map(([program]) => program), ["bun", "cargo", "xcodegen", "xcodebuild"]);
  assert.ok(!commands.at(-1).includes("-scheme"));
});
