import { usePhoneShell } from "../../parts/phoneShellContext";
import { isUnderWay } from "../data/changes/gitWork";
import { usePadData } from "../data/padData";
import { gitWorkText } from "./gitWorkWords";
import { useGitWork } from "./useGitWork";

/** Where the Git work asked for from here stands, and what can be done about it. */
export function GitWorkStatus({ checkout }: { checkout: string }) {
  const { git } = usePadData().changes;
  const { locked } = usePhoneShell();
  const work = useGitWork(checkout);
  const isProblem = work?.step === "refused" || work?.step === "untrusted" || work?.step === "not_done" || work?.step === "cannot_tell";
  const mayRetry = work?.step === "not_done" || work?.step === "untrusted" || (work?.step === "cannot_tell" && work.mayRetry);
  return (
    <div role="status" aria-label="Git on your Mac" className={work ? `git-status ${work.step}` : undefined}>
      {work && (
        <>
          <p className={isProblem ? "problem-text" : ""}>{gitWorkText(work)}</p>
          {work.step === "done" && work.url && (
            <span className="address">{work.url}</span>
          )}
          {work.step === "not_done" && (
            <button type="button" className="tool" disabled={locked} onClick={() => git.checkAgain(checkout)}>
              Check again
            </button>
          )}
          {mayRetry && (
            <button type="button" className="tool" disabled={locked} onClick={() => git.retry(checkout)}>
              Retry
            </button>
          )}
          {!isUnderWay(work) && (
            <button type="button" className="tool" onClick={() => git.dismiss(checkout)}>OK</button>
          )}
        </>
      )}
    </div>
  );
}
