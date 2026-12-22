// Scratch state lives outside the repository: the T3 session token, the disposable
// probe repo, synthesized speech and redacted evidence. Never commit that folder.
import fs from "node:fs";

export const T3_BASE = process.env.VOICE_T3_BASE ?? "http://127.0.0.1:47991";

if (!/^http:\/\/127\.0\.0\.1:\d+$/.test(T3_BASE)) throw new Error("only a loopback fixture is supported");

export function stateDir() {
  const dir = process.env.VOICE_STATE_DIR;
  if (!dir) throw new Error("set VOICE_STATE_DIR to a scratch folder outside the repository");
  fs.mkdirSync(dir, { recursive: true, mode: 0o700 });
  if (fs.statSync(dir).mode & 0o077) throw new Error("use a private scratch directory");
  return dir.endsWith("/") ? dir : dir + "/";
}
