import assert from 'node:assert/strict';
import { existsSync } from 'node:fs';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright-core');

const LIVE_ORIGIN = process.env.LIVE_ORIGIN || 'https://olga.hara.center';
const CHROME_PATH = process.env.CHROME_PATH || '/usr/bin/google-chrome';

async function rpcLive(method, params, id = 1) {
  const res = await fetch(`${LIVE_ORIGIN}/mcp`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
    body: JSON.stringify({ jsonrpc: '2.0', id, method, params }),
  });
  return { status: res.status, headers: res.headers, data: await res.json() };
}

async function runHttpAndCaddyTests() {
  // 1. Live legacy & lead-magnet redirects
  for (const [path, expectedStatus, expectedLocSuffix] of [
    ['/lessons/lesson-6', 301, '/lessons/fastsii-i-slepye-zony/'],
    ['/initiations/initiation-4', 301, '/initiations/chakrovoe-dyhanie-solntse/'],
    ['/guides/5-ezhednevnyh-praktik.pdf', 302, '/#daily'],
  ]) {
    const res = await fetch(`${LIVE_ORIGIN}${path}`, { redirect: 'manual' });
    assert.equal(res.status, expectedStatus, `Expected ${expectedStatus} for ${path}, got ${res.status}`);
    const loc = res.headers.get('location') || '';
    assert.ok(loc.endsWith(expectedLocSuffix), `Expected location ending with "${expectedLocSuffix}" for ${path}, got "${loc}"`);
  }

  // 2. Internal files blocked by Caddy (404)
  for (const internalPath of ['/mcp-server/server.mjs', '/mcp-server/site.sql', '/data/catalog.sql', '/scripts/telegram-bot-rs/schema.sql', '/scripts/ci/src/bin/lint.rs', '/package.json']) {
    const res = await fetch(`${LIVE_ORIGIN}${internalPath}`);
    assert.equal(res.status, 404, `Internal file ${internalPath} must return 404, got ${res.status}`);
  }

  // 3. Public HTML, AI discovery & security headers
  for (const [pubPath, expectedText] of [
    ['/', 'Путь к СЕБЕ Настоящему через ТЕЛО'],
    ['/test-sistemy-tela/', 'Тест: какая система тела требует внимания'],
    ['/courses/koridor-solntsestoyaniya/', 'Коридор Солнцестояния'],
    ['/.well-known/mcp/server-card.json', 'assess_body_system'],
    ['/robots.txt', 'YandexNeuro'],
    ['/llms.txt', '/test-sistemy-tela/'],
    ['/llms-full.txt', 'Коридор Солнцестояния'],
    ['/humans.txt', 'server-card.json'],
    ['/sitemap.xml', '/test-sistemy-tela/'],
  ]) {
    const res = await fetch(`${LIVE_ORIGIN}${pubPath}`);
    assert.equal(res.status, 200, `Expected 200 for live ${pubPath}`);
    const body = await res.text();
    assert.ok(body.includes(expectedText), `Expected "${expectedText}" in live ${pubPath}`);
    assert.ok(res.headers.get('strict-transport-security'), `Missing HSTS on ${pubPath}`);
    if (pubPath === '/' || pubPath === '/test-sistemy-tela/') {
      assert.ok(res.headers.get('content-security-policy'), `Missing CSP on ${pubPath}`);
    }
    if (pubPath === '/.well-known/mcp/server-card.json') {
      assert.equal(res.headers.get('access-control-allow-origin'), '*');
    }
  }
}

async function runLiveMcpTests() {
  const health = await fetch(`${LIVE_ORIGIN}/mcp/health`);
  assert.equal(health.status, 200);
  const healthJson = await health.json();
  assert.equal(healthJson.status, 'ok');
  assert.equal(healthJson.stats.lessons, 14);

  const optRes = await fetch(`${LIVE_ORIGIN}/mcp`, { method: 'OPTIONS' });
  assert.equal(optRes.status, 204);
  const delRes = await fetch(`${LIVE_ORIGIN}/mcp`, { method: 'DELETE' });
  assert.equal(delRes.status, 204);
  const getRes = await fetch(`${LIVE_ORIGIN}/mcp`, { method: 'GET' });
  assert.equal(getRes.status, 405);

  const init = await rpcLive('initialize', {
    protocolVersion: '2025-03-26',
    capabilities: {},
    clientInfo: { name: 'olga-live-e2e', version: '1.0.0' },
  }, 1);
  assert.equal(init.status, 200);
  assert.equal(init.data.result.serverInfo.name, 'olga-hara-center');

  const toolsList = await rpcLive('tools/list', {}, 2);
  assert.equal(toolsList.status, 200);
  assert.equal(toolsList.data.result.tools.length, 11);

  const overview = await rpcLive('tools/call', { name: 'get_course_overview', arguments: {} }, 3);
  const ov = JSON.parse(overview.data.result.content[0].text);
  assert.equal(ov.stats.courses, 3);
  assert.equal(ov.interactive_test_url, 'http://osancara.com/test-sistemy-tela/');
  assert.equal(ov.telegram_bot_url, 'https://t.me/SankaraBot?start=guide');

  const oversized = await fetch(`${LIVE_ORIGIN}/mcp`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(Array.from({ length: 21 }, (_, idx) => ({ jsonrpc: '2.0', id: idx + 1, method: 'tools/list' }))),
  });
  assert.equal(oversized.status, 400);

  const solar = await rpcLive('tools/call', {
    name: 'assess_body_system',
    arguments: { symptoms: 'блок в солнечном сплетении' },
  }, 4);
  const solarJson = JSON.parse(solar.data.result.content[0].text);
  assert.equal(solarJson.primary_system.key, 'solar');
  assert.equal(solarJson.primary_system.recommended_lesson_url, 'http://osancara.com/lessons/energeticheskie-tsentry/');
  assert.equal(solarJson.interactive_test_url, 'http://osancara.com/test-sistemy-tela/');

  const fascia = await rpcLive('tools/call', {
    name: 'assess_body_system',
    arguments: { answers: { q1: 1, q3: 2, q4: 'fascia' } },
  }, 5);
  assert.equal(JSON.parse(fascia.data.result.content[0].text).primary_system.key, 'fascia');

  const searchRes = await rpcLive('tools/call', { name: 'search', arguments: { query: 'фасции' } }, 6);
  const searchJson = JSON.parse(searchRes.data.result.content[0].text);
  assert.ok(searchJson.results.some((r) => r.id === 'lesson:6'));

  const fetched = await rpcLive('tools/call', { name: 'fetch', arguments: { id: 'lesson:6' } }, 7);
  const fetchedJson = JSON.parse(fetched.data.result.content[0].text);
  assert.ok(fetchedJson.url.includes('fastsii-i-slepye-zony'), `Unexpected fetch url: ${fetchedJson.url}`);
  assert.ok(fetchedJson.text.includes('Фасции'));

  const resRead = await rpcLive('resources/read', { uri: 'olga://guide' }, 8);
  assert.ok(resRead.data.result.contents[0].text.includes('Фасции'));

  const prompt = await rpcLive('prompts/get', { name: 'course_guide', arguments: {} }, 9);
  assert.ok(prompt.data.result.messages[0].content.text.includes('Путь к себе через тело'));
}

async function runLiveBrowserTests() {
  const launchOpts = { args: ['--no-sandbox', '--disable-gpu'] };
  if (existsSync(CHROME_PATH)) {
    launchOpts.executablePath = CHROME_PATH;
  }
  if (process.env.OLGA_TEST_CERT_SPKI) launchOpts.args.push(`--ignore-certificate-errors-spki-list=${process.env.OLGA_TEST_CERT_SPKI}`);
  const browser = await chromium.launch(launchOpts);
  try {
    const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
    const page = await context.newPage();
    const pageErrors = [];
    const consoleErrors = [];
    page.on('pageerror', (err) => pageErrors.push(err.message));
    page.on('response', (res) => {
      if (res.url().startsWith(LIVE_ORIGIN) && res.status() >= 400) {
        consoleErrors.push(`HTTP ${res.status()} on ${res.url()}`);
      }
    });
    page.on('console', (msg) => {
      if (msg.type() === 'error') {
        const locUrl = msg.location()?.url || '';
        const isThirdParty = locUrl && !locUrl.startsWith(LIVE_ORIGIN);
        const text = msg.text();
        if (!isThirdParty && !text.includes('clarity.ms') && !text.includes('ERR_NETWORK_CHANGED')) {
          consoleErrors.push(text);
        }
      }
    });

    await page.goto(`${LIVE_ORIGIN}/`, { waitUntil: 'networkidle' });
    assert.equal(await page.locator('.lesson-card').count(), 14);
    assert.equal((await page.locator('a[href^="https://t.me/SankaraBot"]').count()) >= 1, true);

    await page.goto(`${LIVE_ORIGIN}/test-sistemy-tela/`, { waitUntil: 'networkidle' });
    const bars = page.locator('#body-quiz .filter-bar');
    assert.equal(await bars.count(), 6);
    const choices = [0, 2, 2, 1, 0, 3];
    for (let i = 0; i < choices.length; i += 1) {
      await bars.nth(i).locator('.filter-pill').nth(choices[i]).click();
    }
    const resultBox = page.locator('#body-quiz [aria-live="polite"]');
    const resultText = await resultBox.innerText();
    assert.ok(resultText.includes('Главный фокус: Солнечное сплетение'));
    assert.ok(resultText.includes('не является медицинской услугой'));
    await page.locator('#body-quiz button', { hasText: 'Пройти тест заново' }).click();
    assert.ok((await resultBox.innerText()).includes('Отвечено: 0 из 6'));

    assert.deepEqual(pageErrors, [], `Live page errors: ${pageErrors.join('; ')}`);
    assert.deepEqual(consoleErrors, [], `Live first-party console errors: ${consoleErrors.join('; ')}`);
    await context.close();
  } finally {
    await browser.close();
  }
}

async function main() {
  await runHttpAndCaddyTests();
  await runLiveMcpTests();
  await runLiveBrowserTests();
  console.log('HTTPS, Caddy, Remote MCP and browser checks passed.');
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
