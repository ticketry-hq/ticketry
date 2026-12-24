import React from "react";
import ReactDOM from "react-dom/client";
import { Channel, invoke, isTauri } from "@tauri-apps/api/core";

// Text is drawn in the system face, so only the monospaced one is self-hosted.
import "@fontsource-variable/jetbrains-mono/wght.css";
import "../app/styles/tailwind.css";

import { PhoneApp } from "./PhoneApp";
import { createBrowserPhoneLink } from "./link/browserPhoneLink";
import type { PhoneLink } from "./link/phoneLink";
import { createTauriPhoneLink } from "./link/tauriPhoneLink";
import { stayAboveKeyboard } from "./parts/aboveKeyboard";
import { StartupFailure, StartupFailureBoundary } from "./startupFailure";

function createPhoneLink(): PhoneLink {
  if (!isTauri()) return createBrowserPhoneLink();
  return createTauriPhoneLink(invoke, (onFrame) => new Channel<string>(onFrame));
}

/** The app, or in development `?demo=<scenario>` with invented data. */
async function phonePage(): Promise<React.ReactElement> {
  const scenario = new URLSearchParams(window.location.search).get("demo");
  if (import.meta.env.DEV && scenario !== null) {
    const { PhoneDemo } = await import("./demo/PhoneDemo");
    return <PhoneDemo scenario={scenario} />;
  }
  return <PhoneApp link={createPhoneLink()} />;
}

stayAboveKeyboard();

const root = ReactDOM.createRoot(document.getElementById("root")!);

phonePage().then(
  (page) => root.render(
    <React.StrictMode>
      <StartupFailureBoundary>{page}</StartupFailureBoundary>
    </React.StrictMode>,
  ),
  (error: unknown) => {
    console.error("[startup] The phone page could not start", error);
    root.render(<StartupFailure error={error} />);
  },
);
