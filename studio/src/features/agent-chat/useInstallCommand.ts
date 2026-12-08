import { useCallback, useEffect, useRef, useState } from "react";
import {
  runChatHostInstallCommand,
  useChatHostInstall,
  type ChatHostInstallCommand,
} from "./chatHostInstall";
import { installRefusalCopy } from "./chatHostInstallCopy";

export interface InstallCommandRefusal {
  readonly command: ChatHostInstallCommand;
  readonly text: string;
}

/**
 * Runs install commands for one control and keeps the refusal its last click
 * got, shown inline under that button until the install state next changes.
 * After a file chooser closes without a file, the keyboard goes back to the
 * button that opened it.
 */
export function useInstallCommand(): {
  run: (command: ChatHostInstallCommand, button?: HTMLElement | null) => Promise<void>;
  refusal: InstallCommandRefusal | null;
} {
  const stateName = useChatHostInstall()?.state ?? null;
  const [refusal, setRefusal] = useState<InstallCommandRefusal | null>(null);
  const mounted = useRef(true);
  useEffect(() => () => {
    mounted.current = false;
  }, []);
  useEffect(() => setRefusal(null), [stateName]);
  const run = useCallback(async (command: ChatHostInstallCommand, button?: HTMLElement | null) => {
    setRefusal(null);
    const refused = await runChatHostInstallCommand(command);
    if (!mounted.current) return;
    if (refused) setRefusal({ command, text: installRefusalCopy(refused) });
    const lost = document.activeElement === null || document.activeElement === document.body;
    if (button?.isConnected && (lost || refused)) button.focus();
  }, []);
  return { run, refusal };
}
