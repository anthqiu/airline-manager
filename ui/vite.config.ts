import react from '@vitejs/plugin-react';
import { defineConfig } from 'vitest/config';

/**
 * Vite configuration for the Tauri front end.
 *
 * @remarks
 * Tauri expects a fixed dev-server port and serves the production build from
 * `dist/`. Build targets match the oldest web views we support: WebView2 on
 * Windows (Chromium) and WebKit on macOS 12+ and Linux (WebKitGTK).
 */
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
  },
  envPrefix: ['VITE_', 'TAURI_ENV_'],
  build: {
    target: ['chrome105', 'safari15'],
    sourcemap: false,
  },
  test: {
    environment: 'node',
  },
});
