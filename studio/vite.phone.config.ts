import { fileURLToPath } from "node:url";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

import { editionDefine } from "./scripts/edition-build-policy.mjs";
import desktop from "./vite.config";
import { devProxy } from "./vite.proxy";

/**
 * The phone page: its own dev server (:5190) and its own `dist-phone`.
 *
 * It takes the desktop page's module rules but not its plugins, which record
 * the chat page a desktop build ships and capture the desktop's logs.
 */
export default defineConfig({
  define: editionDefine(process.env),
  // Both servers may run at once, and each rewrites its optimizer cache.
  cacheDir: fileURLToPath(new URL("../.ticketry-dev/vite/phone", import.meta.url)),
  plugins: [react()],
  resolve: desktop.resolve,
  server: {
    host: "127.0.0.1",
    port: 5190,
    strictPort: true,
    warmup: { clientFiles: ["./phone.html"] },
    fs: desktop.server?.fs,
    watch: desktop.server?.watch,
    // The page speaks to a Mac's phone link and to nothing else.
    proxy: { "/phone-link": devProxy["/phone-link"], "/phone-files": devProxy["/phone-files"] },
  },
  build: {
    outDir: "dist-phone",
    emptyOutDir: true,
    rollupOptions: { input: "phone.html" },
  },
});
