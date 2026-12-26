import type { ReactNode } from "react";
import type { StartMac } from "./startModel";
import type { AgentStart } from "./useAgentStart";
import { OUTLINED } from "./startStyles";

function Note({ quiet, title, detail, children }: {
  quiet?: boolean; title: string; detail?: string; children?: ReactNode;
}) {
  return (
    <div
      role="status"
      className={`mt-2 border-l-2 py-0.5 pl-3 text-sm ${quiet ? "border-pane-border" : "border-lifecycle-attention"}`}
    >
      <p className={quiet ? "text-text-secondary" : "font-bold text-text-primary"}>{quiet ? title : `! ${title}`}</p>
      {detail ? <p className="text-text-muted">{detail}</p> : null}
      {children ? <div className="mt-1.5 flex flex-wrap gap-2">{children}</div> : null}
    </div>
  );
}

/** Why nothing can start, and each way on. The person picks; nothing is swapped for them. */
export function StartProblemNote({ start, onChooseModel, onRetry, onFixed }: {
  readonly start: AgentStart;
  readonly onChooseModel: () => void;
  readonly onRetry: () => void;
  readonly onFixed: () => void;
}) {
  const { plan, macs } = start;
  const { problem, mac } = plan;
  if (!problem) return null;
  const others = macs.filter((other) => other.macId !== mac.macId && other.macId !== null && !other.blocked);
  // This Mac is the way back; from this Mac, any other that is ready.
  const back: StartMac | undefined = others.find((other) => other.isLocal) ?? others[0];
  const goBack = back ? (
    <button type="button" className={OUTLINED} onClick={() => { start.chooseMac(back); onFixed(); }}>
      {back.isLocal ? `Go back to ${back.name}` : `Run on ${back.name}`}
    </button>
  ) : null;

  if (problem.kind === "mac") {
    return (
      <Note quiet={problem.waiting} title={problem.text}>
        {problem.waiting ? goBack : (
          <>
            {goBack}
            <button type="button" className={OUTLINED} onClick={onRetry}>Try again</button>
          </>
        )}
      </Note>
    );
  }
  const { through } = problem;
  return (
    <Note title={problem.text} detail="Nothing was switched for you. Pick one to carry on.">
      {through ? (
        <button type="button" className={OUTLINED} onClick={() => { start.chooseModel(through); onFixed(); }}>
          Use {through.model.name} through Antigravity
        </button>
      ) : null}
      <button type="button" className={OUTLINED} onClick={onChooseModel}>Choose a model</button>
      {goBack}
    </Note>
  );
}

/** An automatic start that is holding rather than using something else. */
export function WaitingLaunchNote({ message }: { readonly message: string }) {
  return <Note title="An automatic start is waiting" detail={message} />;
}
