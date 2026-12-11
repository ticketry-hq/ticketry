import { BoardSharingConnection } from "./features/board-sharing/boardSharingState";
import React from "react";
import ReactDOM from "react-dom/client";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import StudioApp from "./app/StudioApp";
import { ModalHost } from "./app/modal/ModalHost";
import { DialogHost } from "./app/shell/DialogHost";
import ToastHost from "./app/shell/ToastHost";
import { installDesktopFileLogging } from "./shared/logging/desktopFileLogging";
import { installWebFileLogging } from "./shared/logging/webFileLogging";
import { StudioApolloProvider } from "./shared/apollo/StudioApolloProvider";
import { setLaunchDiscoveryRuntimeInstance } from "./features/agents/status";
import { AppUpdatesLaunchCheck } from "./features/app-updates";

// Self-hosted fonts (Fontsource, upright variable axes only — no external
// request). Hanken Grotesk = UI/body; JetBrains Mono = KEY-N / code.
import "@fontsource-variable/hanken-grotesk/wght.css";
import "@fontsource-variable/jetbrains-mono/wght.css";

// Preload the always-used Latin faces: with font-display:swap, waiting for
// stylesheet-driven discovery causes a visible font flash on cold loads.
import hankenLatinUrl from "@fontsource-variable/hanken-grotesk/files/hanken-grotesk-latin-wght-normal.woff2?url";
import monoLatinUrl from "@fontsource-variable/jetbrains-mono/files/jetbrains-mono-latin-wght-normal.woff2?url";
import "./app/styles/tailwind.css";
import "./app/styles/studio-surface.css";
import { createDesktopRuntime } from "./runtime/desktopRuntime";
import { suppressNativeContextMenu } from "./app/startup/suppressNativeContextMenu";
import { recordStartupStage } from "./app/startup/startupTrace";
import { reportPendingStudioReload } from "./app/startup/reloadStudio";
import {
  initializeBrowserRuntime,
  initializeStudioRuntime,
  runtimeConfiguration,
} from "./runtime";

if (isTauri()) {
  suppressNativeContextMenu();
}

// Studio uses the dark theme from boot.
document.documentElement.classList.add("dark");

for (const href of [hankenLatinUrl, monoLatinUrl]) {
  const link = document.createElement("link");
  link.rel = "preload";
  link.as = "font";
  link.type = "font/woff2";
  link.crossOrigin = "anonymous";
  link.href = href;
  document.head.appendChild(link);
}

const root = ReactDOM.createRoot(document.getElementById("root")!);

async function startStudio(): Promise<void> {
  try {
    if (isTauri()) {
      await installDesktopFileLogging({ invoke });
      recordStartupStage("frontend-file-logging-ready");
      const runtime = await createDesktopRuntime({ invoke, listen });
      initializeStudioRuntime(runtime);
    } else {
      await installWebFileLogging();
      recordStartupStage("frontend-file-logging-ready");
      initializeBrowserRuntime();
    }
    reportPendingStudioReload();
    setLaunchDiscoveryRuntimeInstance(runtimeConfiguration().runtimeInstance ?? null);
    recordStartupStage("frontend-runtime-configured");
    root.render(
      <React.StrictMode>
        <StudioApolloProvider>
          <BoardSharingConnection />
          <div className="h-screen w-screen">
            <div className="studio-surface h-full">
              <AppUpdatesLaunchCheck />
              <StudioApp />
            </div>
            <ModalHost />
            <DialogHost />
            <ToastHost />
          </div>
        </StudioApolloProvider>
      </React.StrictMode>,
    );
    recordStartupStage("frontend-render-scheduled");
  } catch (error) {
    console.error("[startup] Studio could not start", error);
    const message = error instanceof Error ? error.message : String(error);
    root.render(
      <div className="flex h-screen w-screen items-center justify-center bg-pane-bg p-8 text-text-primary">
        <div className="max-w-xl">
          <h1 className="text-lg font-semibold">Studio could not start</h1>
          <p className="mt-2 text-sm text-text-muted">{message}</p>
          <p className="mt-2 text-sm text-text-muted">
            Check the runtime endpoint configuration and reload Studio.
          </p>
        </div>
      </div>
    );
  }
}

void startStudio();
