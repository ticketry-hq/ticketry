import type { ReactNode, RefObject } from "react";
import { CopyCommand } from "../../shared/ui/CopyCommand";
import { useCopyText } from "../../shared/ui/useCopyText";
import { settingsButtonClass } from "../../shared/ui/SettingsPrimitives";
import { expiresInCopy } from "../../shared/utilities/codeCountdown";
import { PHONE_LINK_COPY } from "./phoneLinkCopy";
import {
  TAILSCALE_APP_CLI,
  TAILSCALE_EXAMPLE_ADDRESS,
  TAILSCALE_STOP_COMMAND,
  tailscaleServeCommand,
} from "./tailscaleAddress";

const COPY = PHONE_LINK_COPY.add;
const AWAY = PHONE_LINK_COPY.away;

/** The pairing code, large, with its time left and the address to type. */
export function PhoneCodeCard({
  code,
  address,
  secondsLeft,
  closeRef,
  onClose,
}: {
  code: string;
  address: string;
  secondsLeft: number;
  closeRef: RefObject<HTMLButtonElement>;
  onClose: () => void;
}) {
  const { state, textRef, copy } = useCopyText<HTMLElement>(code);
  const soon = secondsLeft < 60;
  return (
    <div className="flex flex-col gap-4 border border-pane-border bg-pane-bg p-4">
      <div className="flex flex-col gap-2">
        {/* Close is up here so that focusing it keeps the code in view. */}
        <div className="flex items-start justify-between gap-3">
          <p className="min-w-0 text-sm text-text-primary">{COPY.instruction}</p>
          <button ref={closeRef} type="button" onClick={onClose} className={settingsButtonClass("secondary", "shrink-0 py-0.5")}>
            {COPY.done}
          </button>
        </div>
        <div className="flex flex-wrap items-center gap-4">
          <strong
            ref={textRef}
            data-testid="phone-link-code"
            className="select-all font-mono text-[2.25rem] font-semibold leading-tight tracking-[0.12em] text-text-primary"
          >
            {code}
          </strong>
          <button type="button" onClick={() => void copy()} className={settingsButtonClass("secondary", "py-0.5")}>
            {state === "copied" ? COPY.copied : COPY.copyCode}
          </button>
        </div>
        {state === "failed" ? <p role="alert" className="text-sm text-lifecycle-danger">{COPY.copyFailed}</p> : null}
        <p className={`text-sm tabular-nums ${soon ? "text-lifecycle-attention" : "text-text-secondary"}`}>
          {expiresInCopy(secondsLeft)} · {soon ? COPY.expiresSoon : COPY.onceOnly}
        </p>
      </div>
      <div className="flex flex-col gap-3 border-t border-pane-border pt-3">
        <p className="text-sm text-text-primary">{COPY.address}</p>
        <AddressCase label={COPY.hereLabel}>
          <code className="select-all break-all font-mono text-sm text-text-primary">{address}</code>
        </AddressCase>
        <AddressCase label={COPY.awayLabel}>
          <ol className="flex list-decimal flex-col gap-2 pl-5 text-sm text-text-secondary">
            <li>{AWAY.install}</li>
            <li>
              {AWAY.serve}
              <CopyCommand command={tailscaleServeCommand(address)} label={AWAY.serve} />
              <p className="mt-1 text-xs text-text-muted">
                {AWAY.notFound} <code className="select-all break-all font-mono">{TAILSCALE_APP_CLI}</code>
              </p>
            </li>
            <li>
              {AWAY.use}{" "}
              <code className="break-all font-mono text-text-primary">{TAILSCALE_EXAMPLE_ADDRESS}</code>
            </li>
          </ol>
          <p className="mt-2 text-xs text-text-muted">
            {AWAY.stop} <code className="select-all break-all font-mono">{TAILSCALE_STOP_COMMAND}</code>
          </p>
        </AddressCase>
      </div>
    </div>
  );
}

function AddressCase({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-1">
      <p className="text-xs text-text-muted">{label}</p>
      {children}
    </div>
  );
}
