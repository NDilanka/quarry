import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import path from 'node:path';

// Tauri drives the dev server; these settings are the ones its docs require.
export default defineConfig({
  plugins: [react()],
  resolve: {
    alias: { '@': path.resolve(__dirname, 'src') },
  },
  // Tauri expects a fixed port and fails rather than silently moving.
  server: {
    port: 5173,
    strictPort: true,
    watch: {
      // src-tauri is Rust; cargo watches it. Watching it here just burns CPU.
      ignored: ['**/src-tauri/**'],
    },
  },
  // Match the webviews we actually ship to: WebView2 (Chromium) on Windows,
  // WKWebView on macOS, WebKitGTK on Linux. Safari 13 is the WebKit floor.
  build: {
    target: ['es2021', 'chrome100', 'safari13'],
    minify: 'esbuild',
    sourcemap: false,
  },
  test: {
    environment: 'jsdom',
    globals: true,
    include: ['src/**/*.test.{ts,tsx}'],
  },
});
