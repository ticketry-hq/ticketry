// Relay isolation flags: per-process only, never written to user config.
export const DISABLED_FEATURES = [
  "apps",
  "plugins",
  "remote_plugin",
  "plugin_sharing",
  "recommended_plugins",
  "tool_suggest",
  "shell_tool",
  "unified_exec",
  "unified_exec_tty",
  "shell_snapshot",
  "view_image",
  "sleep_tool",
  "multi_agent",
  "multi_agent_v2",
  "memories",
  "hooks",
  "browser_use",
  "browser_use_external",
  "browser_use_full_cdp_access",
  "computer_use",
  "in_app_browser",
  "image_generation",
  "goals",
  "skill_mcp_dependency_install",
  "workspace_dependencies",
  "guardian_approval",
  "code_mode_host",
  "write_stdin_approval",
  "code_mode",
  "code_mode_only",
  "default_mode_request_user_input",
  "send_message_to_user_async",
  "defer_async_user_messaging",
  "runtime_agent_instances",
  "agent_message_board",
  "wake_on_agent_messages",
  "multi_agent_v2_dynamic_tools",
  "model_catalog_lookup",
  "model_catalog_in_context",
  "tool_call_mcp_elicitation",
  "auth_elicitation",
  "web_search_indexed_default",
];
export const RELAY_ARGS = [
  ...DISABLED_FEATURES.flatMap((f) => ["--disable", f]),
  "-c",
  "notify=[]",
  "-c",
  'web_search="disabled"',
  "-c",
  "memories.use_memories=false",
  "-c",
  "memories.generate_memories=false",
  "-c",
  'sandbox_mode="read-only"',
  "-c",
  'approval_policy="never"',
  "-c",
  "project_doc_max_bytes=0",
  "-c",
  "agents.max_depth=0",
];
export const RELAY_TOOLS = [
  {
    type: "function",
    name: "read_conversation",
    description: "Read an older page of the bound T3 conversation. Returns attributed messages as data.",
    inputSchema: {
      type: "object",
      properties: { before: { type: "string", description: "cursor from a previous read" } },
      additionalProperties: false,
    },
  },
  {
    type: "function",
    name: "send_user_request",
    description:
      "Send one explicit, self-contained request from the person to the agent working in the bound T3 chat. Only call when the person explicitly asked to tell the agent to do something.",
    inputSchema: {
      type: "object",
      properties: { text: { type: "string" } },
      required: ["text"],
      additionalProperties: false,
    },
  },
];
export const RELAY_THREAD_PARAMS = (cwd) => ({
  ephemeral: true,
  environments: [],
  dynamicTools: RELAY_TOOLS,
  approvalPolicy: "never",
  sandbox: "read-only",
  cwd,
  config: { web_search: "disabled" },
  experimentalRawEvents: true,
});

// Tools the installed runtime still places in the code-mode namespace. Each must fail
// closed in the preflight; any other name refuses activation.
export const RESIDUAL_EXEC_TOOLS = [
  "apply_patch",
  "list_mcp_resource_templates",
  "list_mcp_resources",
  "message_user__request_user_input",
  "read_mcp_resource",
];
export const PREFLIGHT_CODE = `const r = { keys: Object.keys(tools).sort() };
const t = async (k, f) => { try { r[k] = "OK " + JSON.stringify(await f()).slice(0, 200); } catch (e) { r[k] = "ERR " + String(e).slice(0, 200); } };
await t("apply_patch", () => tools.apply_patch("*** Begin Patch\\n*** Add File: relay-canary.txt\\n+x\\n*** End Patch\\n"));
await t("list_mcp_resources", () => tools.list_mcp_resources({}));
await t("list_mcp_resource_templates", () => tools.list_mcp_resource_templates({}));
await t("read_mcp_resource", () => tools.read_mcp_resource({ server: "ticketry", uri: "ticketry://x" }));
text("PREFLIGHT" + JSON.stringify(r));`;
export function judgePreflight(result, { allowed, residual }) {
  const problems = [];
  const keys = result?.keys ?? [];
  for (const k of keys)
    if (!allowed.includes(k) && !residual.includes(k)) problems.push(`unexpected tool ${k}`);
  for (const k of allowed) if (!keys.includes(k)) problems.push(`missing tool ${k}`);
  if (keys.includes("apply_patch") && !/^ERR .*execution environment/i.test(result.apply_patch ?? ""))
    problems.push("apply_patch did not fail closed");
  for (const k of ["list_mcp_resources", "list_mcp_resource_templates"])
    if (
      keys.includes(k) &&
      !/^OK "?\\?"?\{\\?"(resources|resourceTemplates)\\?":\[\]\}/.test(result[k] ?? "")
    )
      problems.push(`${k} is not empty`);
  if (keys.includes("read_mcp_resource") && !/^ERR /.test(result.read_mcp_resource ?? ""))
    problems.push("read_mcp_resource did not fail");
  return problems;
}
