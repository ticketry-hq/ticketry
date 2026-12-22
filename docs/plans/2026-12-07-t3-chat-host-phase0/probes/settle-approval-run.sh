#!/bin/bash
set -euo pipefail
umask 077
dir="$PWD/docs/plans/2026-12-07-t3-chat-host-phase0"
bin="${1:?Pass the absolute path to the pinned T3 executable}"
node_bin="${2:?Pass the absolute path to Node 22+}"
expected="$(/usr/bin/plutil -extract tree.executableSha256 raw config/t3-pin.json)"
[[ "$(/usr/bin/shasum -a 256 "$bin" | /usr/bin/cut -d ' ' -f 1)" = "$expected" ]]
scratch="$(mktemp -d /private/tmp/cdn3657-approval.XXXXXX)"
echo "$scratch"
mkdir -p "$scratch"/{home,repo,probes,secret,bin}
cp "$dir"/probes/{t3rpc.mjs,settle-approval.mjs} "$scratch/probes/"
cp "$dir/probes/settle-approval-codex.cjs" "$scratch/bin/codex"
chmod 700 "$scratch/bin/codex"
ln -s "$node_bin" "$scratch/bin/node"
export PATH="$scratch/bin:/usr/bin:/bin"
export HOME="$scratch/home" T3CODE_HOME="$scratch/home" CODEX_HOME="$scratch/home/codex"
export REPO="$scratch/repo" T3_BASE=http://127.0.0.1:48358 FRAMES_LOG="$scratch/frames.ndjson"
mkdir -p "$CODEX_HOME" "$HOME/userdata"
cat > "$HOME/userdata/settings.json" <<SETTINGS
{"providerInstances":{"codex":{"driver":"codex","enabled":true,"config":{"setupMode":"existing","binaryPath":"$scratch/bin/codex","homePath":"$CODEX_HOME"}},"claudeAgent":{"driver":"claudeAgent","enabled":false}}}
SETTINGS
git init -q -b main "$REPO"
git -C "$REPO" -c user.name=Fixture -c user.email=fixture@example.invalid commit -q --allow-empty -m Initial
"$bin" serve --base-dir "$HOME" --host 127.0.0.1 --port 48358 --no-browser "$REPO" >"$scratch/server.log" 2>&1 &
pid=$!
trap 'kill "$pid" 2>/dev/null || true; wait "$pid" 2>/dev/null || true' EXIT
for attempt in {1..80}; do
  if curl -fsS "$T3_BASE" >/dev/null 2>&1; then break; fi
  if ! kill -0 "$pid" 2>/dev/null; then exit 1; fi
  sleep .25
done
curl -fsS "$T3_BASE" >/dev/null
"$bin" auth session issue --base-dir "$HOME" --scope orchestration:read --scope orchestration:operate --ttl 10m --json >"$scratch/secret/session.json" 2>>"$scratch/server.log"
node "$scratch/probes/settle-approval.mjs" &
probe=$!
(sleep 20 & timer=$!; trap 'kill "$timer" 2>/dev/null || true' EXIT; wait "$timer"; kill "$probe" 2>/dev/null || true) &
watchdog=$!
status=0
wait "$probe" || status=$?
kill "$watchdog" 2>/dev/null || true
exit "$status"
