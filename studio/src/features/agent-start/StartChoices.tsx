import type { RefObject } from "react";
import { macModelNote } from "./macModelNote";
import { ChatIcon, EffortIcon, MacIcon, TerminalIcon } from "./startIcons";
import { StartMenu, type StartMenuItem } from "./StartMenu";
import type { AgentStart } from "./useAgentStart";

export function EffortChoice({ start }: { start: AgentStart }) {
  const { found, effort, effortLabel } = start.plan;
  const efforts = found?.model.efforts ?? [];
  if (!effortLabel && efforts.length === 0) return null;
  return (
    <StartMenu
      title="Effort"
      label={`Effort: ${effortLabel ?? "Default"}`}
      disabled={efforts.length === 0 || Boolean(start.starting)}
      items={efforts.map(({ id, label }) => ({
        key: id, label, checked: id === effort, onChoose: () => start.chooseEffort(id),
      }))}
    >
      <EffortIcon />
      <span className="truncate">{effortLabel ?? "Default"}</span>
    </StartMenu>
  );
}

const PLAIN = "inline-flex h-7 min-w-0 items-center gap-1.5 px-2 text-sm text-text-secondary";

export function MacChoice({ start, triggerRef, onOpen }: {
  start: AgentStart; triggerRef: RefObject<HTMLButtonElement>; onOpen: () => void;
}) {
  const { macs, plan } = start;
  if (macs.length === 1 && plan.mac === macs[0]) {
    return <span className={PLAIN}><MacIcon name={plan.mac.name} /><span className="truncate">{plan.mac.name}</span></span>;
  }
  return (
    <StartMenu
      title="Run on"
      label={`Run on: ${plan.mac.name}`}
      quiet
      triggerRef={triggerRef}
      disabled={Boolean(start.starting)}
      onOpen={onOpen}
      items={macs.map((mac): StartMenuItem => {
        const note = macModelNote(mac, plan, macs);
        const checked = mac.macId === plan.mac.macId;
        return {
          key: mac.macId ?? "this-mac",
          label: mac.name,
          icon: <MacIcon name={mac.name} />,
          checked,
          description: note?.text,
          warns: note?.warns,
          disabled: mac.blocked !== null && !checked,
          onChoose: () => start.chooseMac(mac),
        };
      })}
    >
      <MacIcon name={plan.mac.name} />
      <span className="truncate">{plan.mac.name}</span>
    </StartMenu>
  );
}

const CHAT_ONLY = {
  antigravity: "Antigravity runs in chat only",
  "other-mac": "A run on another Mac opens in chat",
} as const;

export function HostChoice({ start }: { start: AgentStart }) {
  const { plan, devices, draft } = start;
  const chat = plan.host === "t3_thread";
  const device = devices?.options.find((option) => option.environmentId === draft.chatEnvironmentId) ?? devices?.defaultDevice;
  const text = plan.host === null ? "…" : !chat ? "In terminal" : device ? `In chat · ${device.label}` : "In chat";
  const icon = chat ? <ChatIcon /> : <TerminalIcon />;
  if (!start.chatOffered && plan.mac.isLocal) {
    return <span className={PLAIN}>{icon}<span className="truncate">{text}</span></span>;
  }
  const localNote = plan.mac.isLocal ? start.chatNote : null;
  const chats: StartMenuItem[] = devices
    ? devices.options.map((option) => ({
        key: option.key,
        label: `In chat · ${option.label}`,
        icon: <ChatIcon />,
        checked: chat && option === device,
        description: option.unavailable,
        warns: true,
        disabled: option.unavailable !== null,
        onChoose: () => start.chooseHost("t3_thread", option.environmentId ?? undefined),
      }))
    : [{
        key: "chat", label: "In chat", icon: <ChatIcon />, checked: chat,
        description: localNote, warns: true, disabled: localNote !== null,
        onChoose: () => start.chooseHost("t3_thread"),
      }];
  return (
    <StartMenu
      title="Where it runs"
      label={`Runs ${text.charAt(0).toLowerCase()}${text.slice(1)}`}
      quiet
      disabled={Boolean(start.starting)}
      items={[...chats, {
        key: "terminal",
        label: "In terminal",
        icon: <TerminalIcon />,
        checked: plan.host === "terminal",
        disabled: plan.chatOnly !== null,
        description: plan.chatOnly ? CHAT_ONLY[plan.chatOnly] : "Uses this Mac’s own Claude or Codex sign-in",
        onChoose: () => start.chooseHost("terminal"),
      }]}
    >
      {icon}
      <span className="truncate">{text}</span>
    </StartMenu>
  );
}

export function ScopeChoice({ start, stageName, runsStage }: {
  start: AgentStart; stageName: string; runsStage: boolean;
}) {
  const { plan, hasSavedTicketChoice } = start;
  const names = {
    run: "Just this run",
    ticket: "This ticket and its children",
    stage: `Every ${stageName} run`,
  } as const;
  const item = (scope: keyof typeof names, description: string): StartMenuItem => ({
    key: scope, label: names[scope], description, checked: plan.scope === scope, onChoose: () => start.chooseScope(scope),
  });
  return (
    <StartMenu
      title="Use this model and machine for"
      label={`Use this model and machine for: ${names[plan.scope]}`}
      quiet
      disabled={Boolean(start.starting)}
      items={[
        item("run", hasSavedTicketChoice ? "Stops using it for this ticket’s later runs" : "The stage settings stay as they are"),
        item("ticket", "Automatic starts on them use it too"),
        ...(runsStage ? [item("stage", `Saved as your own choice for ${stageName}`)] : []),
      ]}
    >
      <span className="truncate">{names[plan.scope]}</span>
    </StartMenu>
  );
}
