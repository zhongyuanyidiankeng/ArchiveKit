import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'
import tailwindcss from '@tailwindcss/vite'

// Tauri 2 期望固定端口 + 不清屏（否则 Rust 侧日志被吃掉）。
// 注：Vite 8 默认用 oxc 压缩；写 'esbuild' 需要额外安装 esbuild 包，故显式用 'oxc'。
export default defineConfig({
  plugins: [vue(), tailwindcss()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: { ignored: ['**/src-tauri/**'] },
  },
  build: {
    target: 'chrome105',
    minify: 'oxc',
    sourcemap: false,
  },
})