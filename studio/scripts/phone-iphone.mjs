import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { runCommand } from "../../scripts/e2e-verify/web-process.mjs";
import { resolveEditionBuild } from "./edition-build-policy.mjs";
import { phoneTauriEnvironment, runUntilStopped, studioRoot } from "./phone-dev.mjs";

const xcode = "/Applications/Xcode.app/Contents/Developer";
const tailscale = "/Applications/Tailscale.app/Contents/MacOS/Tailscale";
/** The port `src/features/phone-link/tailscaleAddress.ts` tells people to serve. */
const servedPort = 8444;
const rustTarget = "aarch64-apple-ios";
/** Also the deployment target in the iPhone project. */
const oldestIos = "16.4";
const quickly = { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"], timeout: 60_000 };

/** The address a phone elsewhere types, from `tailscale status --json`. */
export function macAddress(status) {
  const name = JSON.parse(status).Self?.DNSName?.replace(/\.$/, "");
  return name ? `https://${name}:${servedPort}` : null;
}

function findMacAddress(environment) {
  if (environment.TICKETRY_PHONE_MAC_ADDRESS) return environment.TICKETRY_PHONE_MAC_ADDRESS;
  for (const command of ["tailscale", tailscale]) {
    try {
      return macAddress(execFileSync(command, ["status", "--json"], quickly));
    } catch { /* not installed here, or not signed in */ }
  }
  return null;
}

/** The connected iPhones and iPads of `devicectl list devices --json-output`. */
export function connectedDevices(listed) {
  return (JSON.parse(listed).result?.devices ?? [])
    .filter(({ hardwareProperties, connectionProperties }) =>
      ["iOS", "iPadOS"].includes(hardwareProperties?.platform)
      && hardwareProperties?.reality !== "virtual"
      && connectionProperties?.pairingState === "paired"
      && connectionProperties?.tunnelState !== "unavailable")
    .map(({ identifier, deviceProperties }) => ({ id: identifier, name: deviceProperties?.name ?? "iPhone" }));
}

/** The device to install on: the one named, or the only one. Null while none is connected. */
export function chooseDevice(devices, wanted) {
  const names = devices.map(({ name }) => `"${name}"`).join(", ");
  const matching = wanted
    ? devices.filter(({ id, name }) => id === wanted || name.toLowerCase() === wanted.toLowerCase())
    : devices;
  if (matching.length === 1) return matching[0];
  if (devices.length === 0) return null;
  if (matching.length === 0) throw new Error(`no connected device is named "${wanted}". Connected: ${names}`);
  throw new Error(wanted
    ? `several connected devices are named "${wanted}". Give one's identifier: ${matching.map(({ id }) => id).join(", ")}`
    : `several devices are connected: ${names}. Say which one, for example: bun run phone:iphone ${names.split(", ")[0]}`);
}

function findDevices(environment) {
  const folder = mkdtempSync(path.join(tmpdir(), "ticketry-phones-"));
  const answer = path.join(folder, "devices.json");
  try {
    execFileSync("xcrun", ["devicectl", "list", "devices", "--timeout", "20", "--json-output", answer], {
      ...quickly,
      env: environment,
    });
    return connectedDevices(readFileSync(answer, "utf8"));
  } catch {
    return [];
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
}

/** The team of the one Apple Development certificate in the keychain. */
export function teamOf(certificateSubject) {
  return certificateSubject.match(/\bOU\s*=\s*([A-Z0-9]{10})\b/)?.[1] ?? null;
}

function findTeam(environment) {
  if (environment.APPLE_DEVELOPMENT_TEAM) return environment.APPLE_DEVELOPMENT_TEAM;
  try {
    const certificate = execFileSync("security", ["find-certificate", "-c", "Apple Development", "-p"], quickly);
    return teamOf(execFileSync("openssl", ["x509", "-noout", "-subject"], { ...quickly, input: certificate, stdio: ["pipe", "pipe", "ignore"] }));
  } catch {
    return null;
  }
}

/** Everything that is compiled, in order: the page, the Rust library around it, the app around that. */
export function iphoneBuildCommands({ project, team }) {
  return [
    ["bun", "run", "phone:page:build"],
    [
      "cargo", "build", "--locked", "--release", "--lib",
      "--manifest-path", path.join(studioRoot, "src-tauri/Cargo.toml"),
      "--package", "ticketry-phone",
      "--target", rustTarget,
      // Serve the page from inside the app, as `tauri build` does.
      "--features", "tauri/custom-protocol",
    ],
    ["xcodegen", "--quiet", "--spec", path.join(project, "project.yml"), "--project", project],
    [
      "xcodebuild", "-quiet",
      "-project", path.join(project, "TicketryPhone.xcodeproj"),
      // A scheme would ask for the iOS platform download; a target does not.
      "-target", "TicketryPhone",
      "-sdk", "iphoneos",
      "-configuration", "Release",
      `SYMROOT=${path.join(project, "generated/build")}`,
      ...(team
        ? [`DEVELOPMENT_TEAM=${team}`, "-allowProvisioningUpdates", "-allowProvisioningDeviceRegistration"]
        : ["CODE_SIGNING_ALLOWED=NO"]),
    ],
  ];
}

/** The home screen's sizes: iPhone at 2x and 3x, iPad, and the 12.9-inch iPad Pro. */
export const icons = [
  ["AppIcon60x60@2x.png", 120],
  ["AppIcon60x60@3x.png", 180],
  ["AppIcon76x76@2x~ipad.png", 152],
  ["AppIcon83.5x83.5@2x~ipad.png", 167],
];

/** The device draws its own rounded corners and shows a clear pixel as black. */
async function drawIcons(generated, options) {
  const folder = path.join(generated, "icons");
  mkdirSync(folder, { recursive: true });
  const icon = path.join(studioRoot, "src-tauri/icons/icon.png");
  for (const [name, size] of icons) {
    await runCommand(["sips", "-Z", String(size), icon, "--out", path.join(folder, name)], {
      ...options,
      log: undefined,
    });
  }
}

export async function installOnDevice({ device: wanted, environment = process.env, signal, log = process.stdout } = {}) {
  const env = {
    DEVELOPER_DIR: xcode,
    IPHONEOS_DEPLOYMENT_TARGET: oldestIos,
    ...phoneTauriEnvironment(environment),
  };
  const address = findMacAddress(env);
  if (address) env.VITE_PHONE_MAC_ADDRESS = address;
  const team = findTeam(env);
  const options = { cwd: studioRoot, env, log, signal };
  const project = path.join(env.TAURI_APP_PATH, "iphone");
  const generated = path.join(project, "generated");
  const app = path.join(generated, "build/Release-iphoneos/Ticketry Phone.app");

  // A build takes minutes, so a question about the device comes before it.
  if (team) chooseDevice(findDevices(env), wanted);

  await drawIcons(generated, options);
  const [page, library, ...rest] = iphoneBuildCommands({ project, team });
  await runCommand(page, options);
  const swift = path.join(project, "swift-with-native-builds");
  await runCommand(library, { ...options, env: { ...env, PATH: `${swift}:${env.PATH}` } });
  copyFileSync(
    path.join(studioRoot, "src-tauri/target", rustTarget, "release/libticketry_phone_lib.a"),
    path.join(generated, "libticketry_phone_lib.a"),
  );
  for (const command of rest) await runCommand(command, options);
  if (!team) {
    throw new Error("the app builds, but this Mac has no Apple Development certificate to sign it with. Add your Apple account in Xcode > Settings > Accounts, make the certificate under Manage Certificates, then run this again");
  }
  const device = chooseDevice(findDevices(env), wanted);
  if (!device) throw new Error(`built ${app}, but no iPhone or iPad is connected. Connect it with a cable, tap Trust, then run this again`);
  await runCommand(["xcrun", "devicectl", "device", "install", "app", "--device", device.id, app], options);
  log.write(`Installed on ${device.name}.${address ? ` It connects to ${address}.` : ""}\n`);
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  await runUntilStopped((signal) => {
    console.log(resolveEditionBuild().description);
    return installOnDevice({ device: process.argv[2], signal });
  });
}
