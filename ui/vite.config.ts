import { defineConfig, type Plugin } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { cpSync, existsSync, mkdirSync } from 'node:fs';
import { resolve } from 'node:path';

// Bundle the user guide (screenshots + PDFs from docs/manual) with the screens at /manual/.
function manual(): Plugin {
  const src = resolve(__dirname, '../docs/manual');
  return {
    name: 'tablebill-manual',
    writeBundle(opts) {
      const out = resolve(opts.dir || 'dist', 'manual');
      mkdirSync(out, { recursive: true });
      if (existsSync(resolve(src, 'img'))) cpSync(resolve(src, 'img'), resolve(out, 'img'), { recursive: true });
      if (existsSync(resolve(src, 'pdf'))) cpSync(resolve(src, 'pdf'), out, { recursive: true });
    },
  };
}

// The built files are embedded into the TableBill program (crates/tablebill-server).
export default defineConfig({
  plugins: [svelte(), manual()],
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
