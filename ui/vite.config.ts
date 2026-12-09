import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

// The built files are embedded into the TableBill program (crates/tablebill-server).
export default defineConfig({
  plugins: [svelte()],
  build: {
    // Old computers: Windows 10 WebView2, macOS 10.15 Safari 13+, older Linux WebKitGTK.
    target: ['es2019', 'safari13', 'chrome80', 'firefox78'],
    cssTarget: ['safari13', 'chrome80'],
    chunkSizeWarningLimit: 600,
    sourcemap: false,
  },
  server: {
    port: 5173,
    proxy: { '/api': { target: 'http://127.0.0.1:8765', changeOrigin: true } },
  },
});
