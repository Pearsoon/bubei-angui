import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'

const host = process.env.TAURI_DEV_HOST
const android = process.env.BUBEI_ANDROID === '1' || process.env.TAURI_ENV_PLATFORM === 'android'
export default defineConfig({
  plugins: [vue()],
  resolve: { alias: { 'platform.css': android ? '/src/android.css' : '/src/desktop.css' } },
  // All pages and navigation guards use the Composition API.
  define: {
    __VUE_OPTIONS_API__: false,
    'import.meta.env.DESKTOP': !android,
  },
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
