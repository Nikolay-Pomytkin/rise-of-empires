import path from 'node:path'
import tailwindcss from '@tailwindcss/vite'
import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

export default defineConfig({
  base: '/stats/',
  plugins: [react(), tailwindcss()],
  resolve: {
    alias: {
      '@': path.resolve(import.meta.dirname, './src'),
    },
  },
  server: {
    port: 5173,
    proxy: {
      '/stats/api': {
        target: 'http://127.0.0.1:8080',
        changeOrigin: true,
      },
      '/stats/events.csv': {
        target: 'http://127.0.0.1:8080',
        changeOrigin: true,
      },
    },
  },
})
