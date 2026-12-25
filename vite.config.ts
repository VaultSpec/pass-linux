/**
 * Builds the desktop app's window: the Pass web app's own screens (pass-fe/web/src, untouched) behind a small desktop
 * entry (src/main.ts) that routes API calls through the app's Rust side and opens links in the default browser.
 *
 *   npm run dev      # the window's dev server, used by `tauri dev`
 *   npm run build    # dist/, bundled into the app by `tauri build`
 *   PASS_API=… CLOUD_API=… ACCOUNT_API=… npm run build   # against other servers (e.g. a local backend)
 */
import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'

const PASS_API = process.env.PASS_API ?? 'https://pass-api.vaultspec.in'
const CLOUD_API = process.env.CLOUD_API ?? 'https://api.vaultspec.in/v1'
// VaultSpec accounts (sign-in, recovery, moving older accounts): Cloud's root, without /v1.
const ACCOUNT_API = process.env.ACCOUNT_API ?? 'https://api.vaultspec.in'

export default defineConfig({
  plugins: [react()],
  // The web app's sources import their packages by name; resolve every one from this repo's node_modules.
  resolve: { dedupe: ['@noble/hashes', '@noble/curves', '@noble/ciphers', '@serenity-kit/opaque', '@noble/post-quantum', 'hash-wasm', 'jsqr', 'react', 'react-dom', 'lucide-react', 'fflate', 'uqr'] },
  define: {
    'import.meta.env.VITE_PASS_API': JSON.stringify(PASS_API),
    'import.meta.env.VITE_CLOUD_API': JSON.stringify(CLOUD_API),
    'import.meta.env.VITE_ACCOUNT_API': JSON.stringify(ACCOUNT_API),
  },
  // The web app's public/ holds the website (landing pages, screenshots); the window needs only the logo, kept in
  // this repo's public/.
  publicDir: 'public',
  clearScreen: false,
  server: { port: 1420, strictPort: true, host: process.env.TAURI_DEV_HOST || false },
  envPrefix: ['VITE_', 'TAURI_ENV_'],
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    target: 'es2022',
    sourcemap: false,
  },
  worker: { format: 'es' },
})
