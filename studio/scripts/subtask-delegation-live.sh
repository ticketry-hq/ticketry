#!/bin/bash
# The live gate for delegate_to_subtask (CDN-4087): the pinned T3, Ticketry's
# own chat host, MCP listener and ticketry-hook, and a scripted Codex. No
# account, product data directory or paid model is used.
#
#   bash studio/scripts/subtask-delegation-live.sh /absolute/path/to/t3 [--desktop]
#
# --desktop also opens the parent's and the child's chats in the acceptance
# build's embedded web views while both are running. It takes over the screen
# for about a minute. Its 400 ms tab-switch check can miss on a busy Mac, with
# or without a delegated child.
set -euo pipefail
umask 077
bin="${1:?Pass the absolute path to the pinned T3 executable}"
desktop="${2:-}"
root="$(cd "$(dirname "$0")/../.." && pwd)"
tauri="$root/studio/src-tauri"
codex="$root/docs/plans/2026-12-07-t3-chat-host-phase0/probes/delegation/codex.cjs"
expected="$(/usr/bin/plutil -extract tree.executableSha256 raw "$root/config/t3-pin.json")"
if [[ "$bin" != /* || "$(/usr/bin/shasum -a 256 "$bin" | cut -d ' ' -f 1)" != "$expected" ]]; then
  echo "Expected an absolute path to the executable pinned in config/t3-pin.json" >&2
  exit 1
fi
# The live suite accepts only folders under a scratchpad.
base="${TICKETRY_LIVE_SCRATCH:-$(mktemp -d /private/tmp/cdn4087.XXXXXX)/scratchpad}"
mkdir -p "$base"
scratch="$(mktemp -d "$base/live.XXXXXX")"
echo "scratch folder: $scratch"
mkdir -p "$scratch"/{home,codex/bin,codex/home,data/chat-host/t3-home/userdata}
cp -Rc "$(dirname "$bin")" "$scratch/runtime"
cp "$codex" "$scratch/codex/bin/codex"
chmod 700 "$scratch/codex/bin/codex"
ln -s "$(command -v node)" "$scratch/codex/bin/node"
node --input-type=module -e '
  import fs from "node:fs";
  const { guardedWrapper } = await import(process.argv[1]);
  fs.writeFileSync(process.argv[3] + "/t3-guarded", guardedWrapper(process.argv[2], process.argv[3]), { mode: 0o700 });
' "$root/studio/scripts/t3-pin-upgrade-facts.mjs" "$scratch/runtime/t3" "$scratch"
# T3 searches beyond PATH for a provider; name the script so it never finds a
# real Codex.
cat >"$scratch/data/chat-host/t3-home/userdata/settings.json" <<SETTINGS
{
  "providerInstances": {
    "codex": {
      "driver": "codex",
      "enabled": true,
      "config": {
        "setupMode": "existing",
        "binaryPath": "$scratch/codex/bin/codex",
        "homePath": "$scratch/codex/home"
      }
    },
    "claudeAgent": { "driver": "claudeAgent", "enabled": false }
  }
}
SETTINGS
port=""
for candidate in {47331..47336}; do
  if ! /usr/sbin/lsof -nP -iTCP:"$candidate" -sTCP:LISTEN >/dev/null 2>&1; then port="$candidate"; break; fi
done
[[ -n "$port" ]] || { echo "ports 47331-47336 are all in use" >&2; exit 1; }

cd "$tauri"
cargo build -p ticketry-hook --bin ticketry-hook
target="$(cargo metadata --format-version 1 --no-deps | node -pe 'JSON.parse(fs.readFileSync(0, "utf8")).target_directory')"
test_binary="$(cargo test -p ticketry --test ticket_chat_acceptance_live --no-run --message-format=json-render-diagnostics \
  | node -e 'for (const line of require("fs").readFileSync(0, "utf8").split("\n")) { if (!line.startsWith("{")) continue; const row = JSON.parse(line); if (row.executable && row.target?.name === "ticket_chat_acceptance_live") console.log(row.executable); }')"

# Built before the chats start, so a slow build cannot outlast the hold.
if [[ "$desktop" == "--desktop" ]]; then
  (cd "$root/studio" && TICKETRY_AGENT_CHAT=1 node --input-type=module -e '
    const { buildDesktopAcceptance } = await import(process.argv[1]);
    await buildDesktopAcceptance({ environment: process.env });
  ' "$root/studio/scripts/desktop-acceptance-build.mjs")
fi

hold="$scratch/hold.json"
pid=""
# A failed case leaves its sidecar running; only this scratch folder's is stopped.
cleanup() {
  rm -f "$hold" "$scratch/session.token"
  [[ -z "$pid" ]] || kill "$pid" 2>/dev/null || true
  for listener in $(/usr/sbin/lsof -nP -iTCP:"$port" -sTCP:LISTEN -t 2>/dev/null); do
    if ps -o command= -p "$listener" | grep -qF "$scratch/runtime/t3"; then kill "$listener"; fi
  done
}
trap cleanup EXIT

live=(
  /usr/bin/env HOME="$scratch/home" PATH="$scratch/codex/bin:/usr/bin:/bin:/usr/sbin" SHELL=/bin/sh
  TICKETRY_T3_LIVE_EXECUTABLE="$scratch/t3-guarded" TICKETRY_T3_LIVE_BINARY="$scratch/runtime/t3"
  TICKETRY_T3_LIVE_DATA_DIR="$scratch/data" TICKETRY_T3_LIVE_PORT="$port"
  TICKETRY_G1_HOOK="$target/debug/ticketry-hook" TICKETRY_G1_PROVIDER=codex
  TICKETRY_SCRIPTED_CODEX="$scratch/codex"
)
case=(delegation::delegated_subtask_runs_as_a_verified_child --exact --ignored --nocapture --test-threads=1)
if [[ "$desktop" != "--desktop" ]]; then
  "${live[@]}" "$test_binary" "${case[@]}"
  exit
fi

"${live[@]}" TICKETRY_DELEGATION_HOLD="$hold" "$test_binary" "${case[@]}" &
pid=$!
until [[ -s "$hold" ]]; do kill -0 "$pid"; sleep 0.5; done
home="$(/usr/bin/plutil -extract home raw "$hold")"
as_t3=(/usr/bin/env HOME="$scratch/home" T3CODE_HOME="$home" "$scratch/t3-guarded")
"${as_t3[@]}" auth session issue --json --ttl 1h --label ticketry-delegation \
  --scope orchestration:read --scope orchestration:operate --base-dir "$home" 2>/dev/null \
  | node -pe 'JSON.parse(fs.readFileSync(0, "utf8")).token' >"$scratch/session.token"
node -e '
  const [hold, scratch] = process.argv.slice(1);
  const { origin, environmentId, threads, home } = JSON.parse(fs.readFileSync(hold, "utf8"));
  fs.writeFileSync(scratch + "/dev-endpoint.json", JSON.stringify({
    origin, environmentId, threads, bearerTokenFile: scratch + "/session.token",
    pairingCommand: ["/usr/bin/env", "HOME=" + scratch + "/home", "T3CODE_HOME=" + home,
      scratch + "/t3-guarded", "auth", "pairing", "create", "--json", "--base-dir", home],
  }), { mode: 0o600 });
' "$hold" "$scratch"
TICKETRY_DESKTOP_ACCEPTANCE_SKIP_BUILD=1 TICKETRY_AGENT_CHAT_DEV="$scratch/dev-endpoint.json" \
  bun run --cwd "$root/studio" test:e2e:desktop:agent-chat
rm -f "$hold"
wait "$pid"
pid=""
