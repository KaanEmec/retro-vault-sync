import { svelte } from '@sveltejs/vite-plugin-svelte'
import { svelteTesting } from '@testing-library/svelte/vite'
import { defineConfig } from 'vitest/config'

export default defineConfig({
  plugins: [svelte(), svelteTesting()],
  // Tauri expects this port and shows its own errors.
  clearScreen: false,
  server: { port: 1420, strictPort: true, host: '127.0.0.1' },
  // The oldest web views the app supports: macOS 13.3, WebKitGTK 2.40 and WebView2.
  // light-dark() is rewritten for them.
  build: { target: ['safari16.4', 'chrome111'] },
  test: {
    environment: 'jsdom',
    globals: true,
    setupFiles: 'src/test-setup.ts',
    include: ['src/**/*.test.ts'],
    // The test of the colours reads it. Styles are left out otherwise.
    css: { include: /app\.css/ },
    // A failed query names the element, without printing the whole window.
    env: { DEBUG_PRINT_LIMIT: '0' },
  },
})
