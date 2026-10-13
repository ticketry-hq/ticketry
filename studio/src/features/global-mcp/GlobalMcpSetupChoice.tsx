interface Props {
  accepted: boolean;
  disabled: boolean;
  onChange: (accepted: boolean) => void;
}

/** The first-run offer to register Ticketry's MCP server for every CLI session. */
export function GlobalMcpSetupChoice({ accepted, disabled, onChange }: Props) {
  return (
    <fieldset className="space-y-2">
      <legend className="text-xs font-bold uppercase tracking-wider text-text-secondary">
        Ticketry in every terminal
      </legend>
      <label className="flex items-start justify-between gap-4 border border-pane-border bg-pane-bg px-3 py-2 text-sm text-text-primary">
        <span>
          Connect Claude Code and Codex sessions started anywhere on this
          computer to Ticketry while it is running.
          <span className="mt-1 block text-xs text-text-muted">
            Adds a <code>ticketry</code> MCP server to your user-level Claude
            Code and Codex configuration. Uncheck to skip; neither file is
            changed.
          </span>
        </span>
        <input
          type="checkbox"
          aria-label="Set up Ticketry MCP for Claude Code and Codex"
          checked={accepted}
          disabled={disabled}
          onChange={(event) => onChange(event.target.checked)}
          className="mt-1 h-4 w-4 shrink-0 accent-focus-accent"
        />
      </label>
    </fieldset>
  );
}
