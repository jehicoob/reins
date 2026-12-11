import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Configuración recomendada por Tauri: puerto fijo (devUrl en tauri.conf.json)
// y sin limpiar la terminal para no ocultar los mensajes de Rust.
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 5173, strictPort: true },
  build: { target: "es2022" },
});
