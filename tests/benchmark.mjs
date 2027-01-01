import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { existsSync } from 'node:fs';
import { createServer } from 'node:http';
import { performance } from 'node:perf_hooks';
import { createInterface } from 'node:readline';
import { parseArgs } from 'node:util';
import { chromium } from 'playwright-core';
import { createMcpHttpHandler } from '../mcp-server/server.mjs';

const { values } = parseArgs({
  options: { url: { type: 'string' }, runs: { type: 'string', default: '5' } },
});
const runs = Number(values.runs);
assert.ok(Number.isInteger(runs) && runs >= 1 && runs <= 50, '--runs must be an integer from 1 to 50');

function timings(samples) {
  assert.ok(samples.length && samples.every(t => Number.isFinite(t) && t >= 0));
  const sorted = samples.toSorted((a, b) => a - b);
  const mid = Math.floor(samples.length / 2);
  const median = samples.length % 2 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
  const round = t => Number(t.toFixed(3));
  return {
    samples: samples.length,
    medianMs: round(median),
    p95Ms: round(sorted[Math.ceil(samples.length * 0.95) - 1]),
    maxMs: round(sorted.at(-1)),
  };
}

async function withLocalServer(handler, measure) {
  const server = createServer(handler).listen(0, '127.0.0.1');
  await once(server, 'listening');
  try {
    return await measure(`http://127.0.0.1:${server.address().port}/`);
  } finally {
    await server[Symbol.asyncDispose]();
  }
}

async function measurePreview() {
  const preview = spawn('cargo', ['run', '--quiet', '--locked', '--manifest-path', 'scripts/site-tools/Cargo.toml', '--bin', 'preview'], {
    cwd: new URL('../', import.meta.url),
    env: { ...process.env, PORT: '0' },
    stdio: ['ignore', 'pipe', 'inherit'],
  });
  try {
    await once(preview, 'spawn');
    for await (const line of createInterface({ input: preview.stdout })) {
      const url = line.match(/^Preview listening at (http:\/\/127\.0\.0\.1:\d+\/)$/);
      if (url) return await measureBrowser(url[1]);
    }
    throw new Error('Local preview stopped before reporting its address');
  } finally {
    preview.kill();
  }
}

async function measureMcp(origin) {
  const cases = [
    ['get_lesson', { lesson: 6 }, data => data.id === 'lesson:6'],
    ['search_materials', { query: 'фасции слепые зоны', limit: 5 }, data => data.results.some(r => r.id === 'lesson:6')],
    ['assess_body_system', { symptoms: 'блок в солнечном сплетении' }, data => data.primary_system.key === 'solar'],
  ];
  const warmup = 10;
  const samples = 100;
  const results = {};
  for (const [name, args, validate] of cases) {
    const times = [];
    for (let id = 0; id < warmup + samples; id++) {
      const body = JSON.stringify({ jsonrpc: '2.0', id, method: 'tools/call', params: { name, arguments: args } });
      const start = performance.now();
      const response = await fetch(origin + 'mcp', {
        method: 'POST', headers: { 'Content-Type': 'application/json' }, body, signal: AbortSignal.timeout(5000),
      });
      const rpc = await response.json();
      const elapsed = performance.now() - start;
      assert.equal(response.status, 200);
      assert.equal(rpc.id, id);
      assert.ok(rpc.result && !rpc.result.isError, name);
      assert.ok(validate(JSON.parse(rpc.result.content[0].text)), name);
      if (id >= warmup) times.push(elapsed);
    }
    results[name] = timings(times);
  }
  return results;
}

// This function runs inside the page, excluding the Playwright round trip.
async function filterCatalog() {
  const input = document.querySelector('#catalog-search');
  const target = document.querySelector('#meridiany');
  const other = document.querySelector('#telo-mudraya-sistema');
  const times = [];
  for (let i = 0; i < 12; i++) {
    const filtered = i % 2 === 0;
    input.value = filtered ? 'меридианы' : '';
    const start = window.performance.now();
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await new Promise(resolve => window.requestAnimationFrame(resolve));
    // Reading layout after the app's animation frame verifies the result of each action.
    if (!target.offsetWidth || (other.offsetWidth === 0) !== filtered) {
      throw new Error('Catalog did not update after input');
    }
    if (i >= 2) times.push(window.performance.now() - start);
  }
  return times;
}

async function measurePage(browser, url, profile) {
  const requests = [];
  const filters = [];
  const errors = [];
  for (let i = 0; i < runs; i++) {
    const context = await browser.newContext({ ...profile, locale: 'ru-RU', reducedMotion: 'reduce', serviceWorkers: 'block' });
    try {
      const page = await context.newPage();
      page.on('pageerror', e => errors.push(e.message));
      page.on('response', r => {
        if (r.status() >= 400) errors.push(`${r.status()} ${r.url()}`);
      });
      await page.route('**/*', route => {
        const request = route.request();
        if (new URL(request.url()).origin === url.origin && request.method() === 'GET') return route.continue();
        return route.abort();
      });
      const response = await page.goto(url.href);
      assert.equal(response.status(), 200);
      assert.equal(page.url(), url.href);
      await page.waitForFunction(() => window.performance.getEntriesByName('first-contentful-paint').length > 0);
      requests.push(await page.evaluate(() => {
        const [nav] = window.performance.getEntriesByType('navigation');
        return {
          ttfb: nav.responseStart,
          fcp: window.performance.getEntriesByName('first-contentful-paint')[0].startTime,
          load: nav.loadEventEnd,
        };
      }));
      await page.locator('#catalog-search').scrollIntoViewIfNeeded();
      filters.push(...await page.evaluate(filterCatalog));
      assert.deepEqual(errors, []);
    } finally {
      await context.close();
    }
  }
  return {
    ttfb: timings(requests.map(r => r.ttfb)),
    fcp: timings(requests.map(r => r.fcp)),
    load: timings(requests.map(r => r.load)),
    catalogInputToLayout: timings(filters),
  };
}

async function measureBrowser(target) {
  const url = new URL(target);
  assert.ok(['http:', 'https:'].includes(url.protocol) && !url.username && !url.password, 'Expected a public HTTP(S) URL');
  const executablePath = process.env.CHROME_PATH ||
    (existsSync('/usr/bin/google-chrome') ? '/usr/bin/google-chrome' : undefined);
  const browser = await chromium.launch({ executablePath });
  try {
    return {
      chrome: browser.version(),
      mobile: await measurePage(browser, url, {
        viewport: { width: 390, height: 844 }, isMobile: true, deviceScaleFactor: 2, hasTouch: true,
      }),
      desktop: await measurePage(browser, url, { viewport: { width: 1440, height: 900 } }),
    };
  } finally {
    await browser.close();
  }
}

const report = { target: values.url ?? 'local preview', node: process.version, timestamp: new Date().toISOString() };
if (values.url !== undefined) {
  report.browser = await measureBrowser(values.url);
} else {
  report.browser = await measurePreview();
  report.localMcp = await withLocalServer(createMcpHttpHandler(), measureMcp);
}
console.log(JSON.stringify(report, null, 2));
