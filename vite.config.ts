import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'

const host = process.env.TAURI_DEV_HOST
export default defineConfig({
  plugins: [vue()],
  // All pages and navigation guards use the Composition API.
  define: { __VUE_OPTIONS_API__: false },
  server: {
    port: 1420,
    strictPort: true,
    host: host || 'localhost',
    hmr: host ? { protocol: 'ws', host, port: 1421 } : undefined,
    watch: { ignored: ['**/src-tauri/**', '**/.tools/**'] },
    fs: { deny: ['.env', '.env.*', '*.{crt,pem}', '**/.git/**', '**/.tools/**', '**/*.sqlite*'] }
  },
  build: { target: ['es2020', 'chrome100', 'safari15'] }
})
