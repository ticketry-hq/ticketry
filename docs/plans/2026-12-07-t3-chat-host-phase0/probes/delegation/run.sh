#!/bin/bash
set -euo pipefail
umask 077
bin="${1:?Pass the absolute path to the pinned T3 executable}"
node_bin="$(command -v node)"
here="$(cd "$(dirname "$0")" && pwd)"
expected="$(/usr/bin/plutil -extract tree.executableSha256 raw config/t3-pin.json)"
if [[ "$bin" != /* || "$(/usr/bin/shasum -a 256 "$bin" | cut -d ' ' -f 1)" != "$expected" ]]; then
  echo "Expected an absolute path to the executable pinned in config/t3-pin.json" >&2
  exit 1
fi
scratch="$(mktemp -d /private/tmp/cdn4086.XXXXXX)"
echo "$scratch"
mkdir -p "$scratch"/{home/userdata,home/codex,repo,probes,secret,bin}
cp "$here"/../{identity-mcp,t3rpc}.mjs "$here"/*.mjs "$scratch/probes/"
cp "$here"/codex.cjs "$scratch/bin/codex"
chmod 700 "$scratch/bin/codex"
ln -s "$node_bin" "$scratch/bin/node"
port="$("$node_bin" -e 'const s=require("net").createServer().listen(0,"127.0.0.1",()=>{console.log(s.address().port);s.close()})')"
cd "$scratch"
isolated=(
  /usr/bin/env -i PATH="$scratch/bin:/usr/bin:/bin" HOME="$scratch/home"
  T3CODE_HOME="$scratch/home" CODEX_HOME="$scratch/home/codex" TMPDIR="$scratch"
  REPO="$scratch/repo" T3_BASE="http://127.0.0.1:$port" FRAMES_LOG="$scratch/frames.ndjson"
)
cat >home/userdata/settings.json <<SETTINGS
{
  "providerInstances": {
    "codex": {
      "driver": "codex",
      "enabled": true,
      "config": {
        "setupMode": "existing",
        "binaryPath": "$scratch/bin/codex",
        "homePath": "$scratch/home/codex"
      }
    },
    "claudeAgent": {
      "driver": "claudeAgent",
      "enabled": false
    }
  },
  "mcpServers": {
    "ticketry-r1": {
      "enabled": false,
      "transport": {
        "type": "stdio",
        "command": "$scratch/bin/node",
        "args": [
          "$scratch/probes/identity-mcp.mjs"
        ],
        "env": [
          {
            "name": "TICKETRY_MCP_AUTHORIZATION",
            "value": "fixture-only",
            "sensitive": true
          }
        ]
      }
    }
  }
}
SETTINGS
"${isolated[@]}" git init -q -b main repo
"${isolated[@]}" git -C repo -c user.name=Fixture -c user.email=fixture@example.invalid commit -q --allow-empty -m Initial
"${isolated[@]}" "$bin" serve --base-dir "$scratch/home" --host 127.0.0.1 --port "$port" --no-browser "$scratch/repo" >server.log 2>&1 &
pid=$!
cleanup() {
  kill "$pid" 2>/dev/null || true
  wait "$pid" 2>/dev/null || true
  unlink secret/session.json 2>/dev/null || true
}
trap cleanup EXIT
for attempt in {1..80}; do
  kill -0 "$pid"
  if /usr/bin/curl --noproxy "*" --max-time 1 -fsS "http://127.0.0.1:$port" >/dev/null 2>&1; then break; fi
  sleep .25
done
kill -0 "$pid"
"${isolated[@]}" "$bin" auth session issue --base-dir "$scratch/home" --scope orchestration:read --scope orchestration:operate --ttl 10m --json >secret/session.json 2>>server.log
"${isolated[@]}" node probes/proof.mjs
