import { existsSync, readFileSync } from "node:fs";
import { dirname, extname, join, resolve } from "node:path";
import { parseArgs } from "node:util";

// `--root` points the gate at another checkout; its tests use fixture trees.
const { values: options } = parseArgs({ options: { root: { type: "string" } } });
const root = resolve(options.root ?? join(import.meta.dirname, ".."));
const sourceRoot = join(root, "studio", "src");
// The desktop page and the phone page.
const entries = [join(sourceRoot, "main.tsx"), join(sourceRoot, "phone", "main.tsx")];
const extensions = [".ts", ".tsx"];
// Browser development attaches terminals over the Rust adapter's `/ws/terminal`
// socket, and only the browser attach client may open it.
const terminalSocketRoute = /["']\/ws\/terminal["']\s*:\s*\{[^}]*\}/;
const terminalSocketClient = join(sourceRoot, "features", "agents", "terminal", "internal", "browserTerminalClient.ts");
const forbidden = [
  ["generated OpenAPI SDK", /@worktracker\/typescript-sdk/],
  ["retired REST client", /shared\/api\/client/],
  ["retired authenticated HTTP helper", /authenticatedHostFetch/],
  ["REST runtime fallback", /\brest\s*:/],
  // Exactly `/ws/terminal`: `\b` would accept `/ws/terminal-status` and `/ws/terminal/status`.
  ["retired status socket", /\/ws\/(?!terminal(?![\w/-]))[\w-]+/],
  ["WebSocket outside the browser terminal client", /new\s+WebSocket\s*\(/, terminalSocketClient],
  ["retired backend URL", /(?:\/api\/work-tracker|VITE_(?:WT|AGENT)_API)/],
];

function localModule(from, specifier) {
  if (!specifier.startsWith(".")) return null;
  const base = resolve(dirname(from), specifier);
  const candidates = extname(base)
    ? [base]
    : [...extensions.map((extension) => `${base}${extension}`), ...extensions.map((extension) => join(base, `index${extension}`))];
  return candidates.find(existsSync) ?? null;
}

function imports(source) {
  return [...source.matchAll(/(?:import|export)\s+(?:[^"']*?\s+from\s+)?["']([^"']+)["']/gs)]
    .filter((match) => !/^(?:import|export)\s+type\b/.test(match[0]))
    .map((match) => match[1]);
}

const visited = new Set();
const pending = [...entries];
const parent = new Map();
const findings = [];
const retiredPaths = [
  "backend/manage.py",
  "backend/pyproject.toml",
  "backend/studio_server",
  "backend/sidecar_packaging",
  "surfaces/worktracker-agent",
  "surfaces/worktracker-sdk",
  "surfaces/worktracker-typescript-sdk",
  "openapi.json",
  "openapitools.json",
  "scripts/export-openapi.mjs",
  "scripts/generate-python-sdk.mjs",
  "scripts/generate-typescript-sdk.mjs",
  "studio/src-tauri/src/sidecar_supervision",
  "studio/src-tauri/src/desktop/backend_launch.rs",
  "studio/src-tauri/src/desktop/sidecar_probe.rs",
];
for (const relative of retiredPaths) {
  if (existsSync(join(root, relative))) {
    findings.push(`${relative}: retired runtime or generated contract still exists`);
  }
}
while (pending.length) {
  const file = pending.pop();
  if (!file || visited.has(file)) continue;
  visited.add(file);
  const source = readFileSync(file, "utf8");
  for (const [label, pattern, allowedIn] of forbidden) {
    if (file === allowedIn) continue;
    source.split("\n").forEach((line, index) => {
      const trimmed = line.trim();
      if (!trimmed.startsWith("//") && !trimmed.startsWith("*") && pattern.test(line)) {
        findings.push(`${file.slice(root.length + 1)}:${index + 1}: ${label}`);
      }
      pattern.lastIndex = 0;
    });
  }
  for (const specifier of imports(source)) {
    const target = localModule(file, specifier);
    if (target) {
      if (!parent.has(target)) parent.set(target, file);
      pending.push(target);
    }
  }
}

const packageJson = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));
if (/backend|python|uvicorn/i.test(packageJson.scripts.web ?? "")) {
  findings.push("package.json: browser development starts a retired product backend");
}
const proxy = readFileSync(join(root, "studio", "vite.proxy.ts"), "utf8").replace(terminalSocketRoute, "");
if (/^[^/\n]*["']\/api/m.test(proxy) || /\bws\s*:/m.test(proxy) || /^[^/\n]*["']\/ws\//m.test(proxy)) {
  findings.push("studio/vite.proxy.ts: development proxy exposes retired REST or WebSocket routing");
}
const mcpRuntime = readFileSync(
  join(
    root,
    "studio",
    "src-tauri",
    "crates",
    "app",
    "ticketry-desktop",
    "src",
    "desktop",
    "mcp_runtime.rs",
  ),
  "utf8",
);
if (/TcpListener|SocketAddr|MCP_PORT|requested_port/.test(mcpRuntime.split("#[cfg(test)]")[0])) {
  findings.push("studio/src-tauri/crates/app/ticketry-desktop/src/desktop/mcp_runtime.rs: MCP must use the owned data-directory socket");
}
const shippingFiles = [
  "package.json",
  ".github/workflows/ci.yml",
  "studio/release/manifest.v1.json",
  "studio/scripts/desktop-dev.mjs",
  "studio/scripts/desktop-smoke.mjs",
  "studio/scripts/release-build.mjs",
  "studio/src-tauri/tauri.conf.json",
  "scripts/web-dev.mjs",
];
const retiredShippingReference = /(?:muxed-backend|build-sidecar|sidecar_version|openapi:export|python-sdk|MUXED_(?:DESKTOP_)?BACKEND_PORT|\/api\/work-tracker)/i;
for (const relative of shippingFiles) {
  const source = readFileSync(join(root, relative), "utf8");
  if (retiredShippingReference.test(source)) {
    findings.push(`${relative}: shipping command or manifest references the retired runtime`);
  }
}

if (findings.length) {
  const explain = (finding) => {
    const relative = finding.split(":")[0];
    let file = join(root, relative);
    const chain = [];
    while (parent.has(file)) {
      file = parent.get(file);
      chain.unshift(file.slice(root.length + 1));
    }
    return chain.length ? `${finding} (via ${chain.join(" -> ")})` : finding;
  };
  console.error("Shipping caller gate failed:\n" + findings.map(explain).join("\n"));
  process.exitCode = 1;
} else {
  console.log(`Shipping caller gate passed across ${visited.size} reachable Studio modules.`);
}
