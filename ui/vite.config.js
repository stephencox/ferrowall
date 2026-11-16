import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// OPN_API points the dev server at an API: the local fixture server by
// default, or the test VM with OPN_API=http://127.0.0.1:10443.
export default defineConfig({
  plugins: [react()],
  build: { chunkSizeWarningLimit: 900 },
  server: {
    port: 5173,
    proxy: {
      "/api": process.env.OPN_API || "http://127.0.0.1:12745",
    },
  },
});
