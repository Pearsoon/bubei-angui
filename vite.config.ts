import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'

const host = process.env.TAURI_DEV_HOST
export default defineConfig(({ mode }) => {
  const android = mode === 'android'
  return {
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
      hmr: host ? { host } : undefined,
      watch: { ignored: ['**/src-tauri/**', '**/.tools/**'] },
    fs: { deny: ['.env', '.env.*', '*.{crt,pem,keystore,jks,p12,pass}', '**/.git/**', '**/.tools/**', '**/{backups,release,design}/**', '**/*.sqlite*'] }
    },
    build: {
      modulePreload: { polyfill: false },
      outDir: android ? 'dist/android' : 'dist/desktop',
      target: ['es2020', 'chrome100']
    }
  }
})
