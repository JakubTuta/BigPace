import react from '@vitejs/plugin-react';
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vite';

export default defineConfig({
  root: fileURLToPath(new URL('.', import.meta.url)),
  plugins: [react()],
  // Tauri prints its own messages and expects this exact address
  clearScreen: false,
  server: { port: 1420, strictPort: true },
});
