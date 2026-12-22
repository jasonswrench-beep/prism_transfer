import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

// `npm run dev` proxies /rpc to the development bridge (`cargo run -p transfer-engine --example bridge`, port 4897), so the screens
// can be tried in a browser against the real engine. A Tauri build ignores the proxy.
export default defineConfig({
  base: './',
  plugins: [react()],
  build: { outDir: 'dist', sourcemap: false },
  clearScreen: false,
  server: {
    // The help pages are in docs/guide.
    fs: { allow: ['../..'] },
    proxy: {
      '/rpc': { target: process.env.PRISMTRANSFER_BRIDGE ?? 'http://127.0.0.1:4897', changeOrigin: false },
    },
  },
});
