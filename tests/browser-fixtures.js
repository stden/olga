import { expect, test as base } from '@playwright/test';

export { expect };
export const test = base.extend({
  checkBrowserErrors: [async ({ page, baseURL }, use) => {
    const errors = [];
    const origin = new URL(baseURL).origin;

    // Keep analytics outside functional tests so that the test visits stay local.
    await page.route(/^https:\/\/(?:[^/]+\.)?clarity\.ms\//, (route) => route.fulfill({
      contentType: 'application/javascript',
      body: '',
    }));
    page.on('pageerror', (error) => errors.push(error.message));
    page.on('console', (message) => {
      if (message.type() === 'error') errors.push(message.text());
    });
    page.on('response', (response) => {
      const url = new URL(response.url());
      if (url.origin !== origin) return;
      if (response.status() >= 400) {
        errors.push(`${response.status()} ${response.url()}`);
      }
      const format = url.pathname.match(/\.(avif|webp)$/)?.[1];
      if (format && response.status() === 200) {
        const type = response.headers()['content-type']?.split(';')[0];
        if (type !== `image/${format}`) errors.push(`${url.pathname} served as ${type ?? 'unknown type'}`);
      }
    });

    await use();
    expect(errors).toEqual([]);
  }, { auto: true }],
});
