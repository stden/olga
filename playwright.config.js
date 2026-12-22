import { existsSync } from 'node:fs';
import { defineConfig } from '@playwright/test';

const port = process.env.PORT ?? '4173';
const baseURL = process.env.PLAYWRIGHT_BASE_URL ?? `http://127.0.0.1:${port}`;
const executablePath = process.env.CHROME_PATH ||
  (existsSync('/usr/bin/google-chrome') ? '/usr/bin/google-chrome' : undefined);

export default defineConfig({
  testDir: './tests',
  testMatch: '**/*.spec.js',
  outputDir: './test-results',
  forbidOnly: Boolean(process.env.CI),
  workers: 1,
  use: {
    baseURL,
    browserName: 'chromium',
    launchOptions: { executablePath },
    locale: 'ru-RU',
    colorScheme: 'light',
    reducedMotion: 'reduce',
    screenshot: 'only-on-failure',
    trace: 'retain-on-failure',
  },
  webServer: process.env.PLAYWRIGHT_BASE_URL ? undefined : {
    command: 'npm run preview',
    timeout: 180_000,
    url: baseURL,
    reuseExistingServer: false,
  },
});
