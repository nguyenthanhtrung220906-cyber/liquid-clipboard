import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: './tests/browser',
  outputDir: 'artifacts/stage02-playwright',
  use: { channel: 'msedge', baseURL: 'http://127.0.0.1:1420', colorScheme: 'dark' },
  webServer: { command: 'npm run dev', url: 'http://127.0.0.1:1420', reuseExistingServer: false },
});
