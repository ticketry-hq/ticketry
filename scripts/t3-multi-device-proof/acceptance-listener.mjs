import { realpath } from "node:fs/promises";
import { join } from "node:path";
import { requireValue } from "./acceptance-package.mjs";

export async function profileRoot(path) {
  const root = await realpath(path);
  requireValue(/^\/private\/tmp\/cdn3623\.[a-zA-Z0-9]+$/.test(root), "Use the scratch root printed by prepare");
  return root;
}

function names(pid, filter) {
  const result = Bun.spawnSync(["/usr/sbin/lsof", "-nP", "-a", "-p", pid, ...filter, "-Fn"], {
    stdin: "ignore", stdout: "pipe", stderr: "pipe", timeout: 5000,
  });
  const stdout = result.stdout.toString();
  requireValue(result.exitCode === 0 || (result.exitCode === 1 && !stdout && !result.stderr.length),
    "Could not inspect the scratch process");
  return stdout.split("\n").filter((line) => line.startsWith("n")).map((line) => line.slice(1));
}

export function countBoardListeners(addresses) {
  // BOARD_LINK_PORTS in ticketry-board-link/src/listener.rs.
  const board = addresses.filter((address) => /:4519[1-4]$/.test(address));
  const loopback = board.filter((address) => address.startsWith("127.0.0.1:")).length;
  return { loopback, other: board.length - loopback };
}

export function boardListeners(root, pid) {
  requireValue(/^[1-9][0-9]{0,8}$/.test(pid), "Use the PID of the launched scratch app");
  const binary = join(root, "Ticketry.app", "Contents", "MacOS", "ticketry");
  const verifyProcess = () => {
    requireValue(names(pid, ["-d", "txt"]).includes(binary), "PID does not own the staged Ticketry executable");
  };
  verifyProcess();
  const listeners = countBoardListeners(names(pid, ["-iTCP", "-sTCP:LISTEN"]));
  verifyProcess();
  return listeners;
}
