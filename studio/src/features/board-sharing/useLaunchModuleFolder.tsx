import { useCallback, useEffect, useRef, useState } from "react";
import { studioRuntime } from "../../runtime";
import type { BoardModuleRepository } from "../../runtime/moduleRepository";
import { getModuleFolder } from "../module-links";
import { readBoardModuleRepositories } from "./boardModuleRepositories";
import { RequiredModuleFolder } from "./RequiredModuleFolder";

export function useLaunchModuleFolder(moduleId: string | null, itemId: string) {
  const [pending, setPending] = useState(false);
  const [request, setRequest] = useState<{
    itemId: string;
    moduleId: string;
    repositories: BoardModuleRepository[];
    proceed(): void;
  } | null>(null);
  const inProgress = useRef(false);
  const current = useRef({ moduleId, itemId });
  const mounted = useRef(true);
  current.current = { moduleId, itemId };
  useEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; };
  }, []);
  const active = request?.moduleId === moduleId && request.itemId === itemId ? request : null;

  const launch = useCallback(async (proceed: () => void) => {
    if (active || inProgress.current) return;
    if (!moduleId || getModuleFolder(moduleId) || !studioRuntime().prepareBoardModuleFolder) {
      proceed();
      return;
    }
    inProgress.current = true;
    setPending(true);
    let repositories: BoardModuleRepository[] = [];
    try {
      repositories = await readBoardModuleRepositories(moduleId, "network-only");
    } catch {
      // The ordinary launch remains responsible for explaining its own folder gate.
    } finally {
      inProgress.current = false;
      setPending(false);
    }
    if (!mounted.current || current.current.itemId !== itemId || current.current.moduleId !== moduleId) return;
    if (repositories.length === 0 || getModuleFolder(moduleId)) {
      proceed();
      return;
    }
    setRequest({ moduleId, itemId, repositories, proceed });
  }, [active, itemId, moduleId]);

  return {
    launch,
    pending: pending || active !== null,
    prompt: active && (
      <RequiredModuleFolder
        key={active.itemId}
        moduleId={active.moduleId}
        repository={active.repositories[0]!}
        alternatives={active.repositories}
        intent="launch"
        onReady={() => {
          setRequest(null);
          if (mounted.current && current.current.itemId === active.itemId && current.current.moduleId === active.moduleId) active.proceed();
        }}
        onCancel={() => setRequest(null)}
      />
    ),
  };
}
