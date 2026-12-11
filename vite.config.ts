import { defineConfig } from "vite";

// Tauri espera porta fixa em dev.
export default defineConfig({
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: { target: "es2022", outDir: "dist" },
});
