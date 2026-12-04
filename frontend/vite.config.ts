import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";

/**
 * Dev server only: a request for a hidden file ("/.env", "/.git/config") redirects to the app
 * instead of showing Vite's 403 page. Vite's own "/node_modules/.vite/" paths are left alone.
 */
const redirectHiddenFiles = (): Plugin => ({
  name: "redirect-hidden-files",
  apply: "serve",
  configureServer(server) {
    server.middlewares.use((req, res, next) => {
      if (/\/\.(?!vite\/)/.test(req.url ?? "")) {
        res.statusCode = 302;
        res.setHeader("Location", "/");
        res.end();
        return;
      }
      next();
    });
  },
});

export default defineConfig({
  plugins: [react(), redirectHiddenFiles()],
  server: { port: 5173, strictPort: true },
  build: {
    // Mapbox GL (~1.6 MB) is in the lazily loaded map chunk, not in the landing page.
    chunkSizeWarningLimit: 2000,
  },
});
