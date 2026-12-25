import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'

export default defineConfig({
  plugins: [vue()],
  base: './',
  server: {
    port: 5173,
    strictPort: true,
    watch: { ignored: ['**/.desktop-tools/**', '**/.pnpm-store/**', '**/src-tauri/target/**', '**/src-tauri/gen/**', '**/release/**', '**/modules/csharp-helper/bin/**', '**/modules/csharp-helper/obj/**'] },
  },
})
