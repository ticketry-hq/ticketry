import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { studioRuntime, type StudioRuntime } from "../../runtime";
import type { BoardModuleRepository } from "../../runtime/moduleRepository";
import { ModalSurface } from "../../shared/ui/ModalSurface";
import { SettingsStatusLine, settingsButtonClass } from "../../shared/ui/SettingsPrimitives";
import { ModuleFolderSelection, useModuleFolderSelection } from "../agents/terminal/ModuleFolderSelection";
import { moduleFolderSaveError, setModuleFolder } from "../module-links";
import { useBoardMacs } from "./useBoardMacs";

export function RequiredModuleFolder({
  moduleId,
  repository,
  alternatives,
  intent,
  onReady,
  onCancel,
  runtime = studioRuntime(),
}: {
  moduleId: string;
  repository: BoardModuleRepository;
  alternatives?: readonly BoardModuleRepository[];
  intent: "move" | "launch";
  onReady(): void;
  onCancel(): void;
  runtime?: StudioRuntime;
}) {
  const [sourceMacId, setSourceMacId] = useState(repository.sourceMacId);
  const remote = alternatives?.find((item) => item.sourceMacId === sourceMacId) ?? repository;
  const roster = useBoardMacs(true).data?.boardMacs.nodes;
  const macName = (id: string) => roster?.find((mac) => mac.id === id)?.name;
  const supplier = macName(remote.sourceMacId);
  const title = intent === "move" ? "Choose a folder to finish moving" : "Choose a folder to launch here";
  const selection = useModuleFolderSelection({ runtime });
  const [phase, setPhase] = useState<"clone" | "existing" | "saving" | null>(null);
  const [error, setError] = useState<string | null>(null);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; };
  }, []);

  async function prepare(mode: "clone" | "existing") {
    if (phase || !selection.isValid || !runtime.prepareBoardModuleFolder) return;
    const path = selection.value.trim();
    setPhase(mode);
    setError(null);
    try {
      await runtime.prepareBoardModuleFolder({ moduleId, sourceMacId: remote.sourceMacId, repositoryAddress: remote.repositoryAddress, path, mode });
      if (!mounted.current) return;
      setPhase("saving");
      const linked = await setModuleFolder(moduleId, path, runtime);
      if (!mounted.current) return;
      if (linked) onReady();
      else setError("Folder setup was cancelled. Use the existing checkout to resume.");
    } catch (cause) {
      setError(
        typeof cause === "string" ? cause :
          moduleFolderSaveError(cause, "Ticketry could not prepare the Module folder. Choose another folder or retry."),
      );
    } finally {
      setPhase(null);
    }
  }

  return createPortal(
    <ModalSurface title={title} onClose={() => { if (!phase) onCancel(); }} width="w-[min(32rem,calc(100vw-2rem))]">
      <div className="space-y-3 text-sm">
        {alternatives && alternatives.length > 1 ? (
          <label className="grid gap-1">
            Repository
            <select
              disabled={phase !== null}
              className="border border-pane-border bg-pane-bg px-2 py-1"
              value={remote.sourceMacId}
              onChange={(event) => setSourceMacId(event.target.value)}
            >
              {alternatives.map((item) => {
                const name = macName(item.sourceMacId);
                return <option key={item.sourceMacId} value={item.sourceMacId}>{name ? `${item.repositoryAddress} (${name})` : item.repositoryAddress}</option>;
              })}
            </select>
          </label>
        ) : <p className="break-all">Repository <code>{remote.repositoryAddress}</code></p>}
        <p>{supplier ? `${supplier} uses this repository.` : "Another Mac on this board uses this repository."}</p>
        <p>Choose an existing checkout or an empty folder to clone into on this Mac.</p>
        <ModuleFolderSelection selection={selection} ariaLabel="Module folder" disabled={phase !== null} />
        {phase && <SettingsStatusLine tone="attention">{phase === "clone" ? "Cloning repository…" : phase === "existing" ? "Checking repository…" : "Saving Module folder…"}</SettingsStatusLine>}
        {error && <SettingsStatusLine tone="danger">{error}</SettingsStatusLine>}
        <div className="flex flex-wrap gap-2">
          <button type="button" disabled={phase !== null} onClick={onCancel} className={settingsButtonClass("secondary")}>Cancel</button>
          <button type="button" disabled={phase !== null || !selection.isValid} onClick={() => void prepare("existing")} className={settingsButtonClass("secondary")}>Use existing checkout</button>
          <button type="button" disabled={phase !== null || !selection.isValid} onClick={() => void prepare("clone")} className={settingsButtonClass("primary")}>Clone repository</button>
        </div>
      </div>
    </ModalSurface>,
    document.body,
  );
}
