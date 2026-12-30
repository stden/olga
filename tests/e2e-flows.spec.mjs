import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { existsSync, readFileSync, statSync } from 'node:fs';
import { createServer } from 'node:http';
import { request as httpsRequest } from 'node:https';
import { createRequire } from 'node:module';
import { extname, join, resolve } from 'node:path';
import { after, before, describe, test } from 'node:test';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright-core');

const ROOT = resolve(import.meta.dirname, '..');
const PUBLIC_ORIGIN = 'http://osancara.com';
const MCP_LOCAL_URL = process.env.MCP_LOCAL_URL || 'http://127.0.0.1:8250';
const CHROME_PATH = process.env.CHROME_PATH || '/usr/bin/google-chrome';

const MIME_TYPES = {
  '.avif': 'image/avif',
  '.css': 'text/css; charset=utf-8',
  '.html': 'text/html; charset=utf-8',
  '.js': 'application/javascript; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.mjs': 'application/javascript; charset=utf-8',
  '.pdf': 'application/pdf',
  '.png': 'image/png',
  '.svg': 'image/svg+xml',
  '.txt': 'text/plain; charset=utf-8',
  '.webp': 'image/webp',
  '.xml': 'application/xml; charset=utf-8',
};

const LAZY_MEDIA_FIXTURE_HTML = `<!doctype html>
<html lang="ru">
<head>
  <meta charset="utf-8">
  <title>Lazy Media E2E Fixture</title>
  <link rel="icon" href="/favicon.svg">
  <style>.is-hidden { display: none !important; }</style>
</head>
<body>
  <main>
    <audio id="deferred-audio" controls preload="none" data-src="/favicon.svg">
      <source data-src="/favicon.svg" type="audio/mpeg">
    </audio>
    <div id="facade-audio" data-lazy-media data-media-kind="audio" data-media-src="/favicon.svg" data-media-title="Аудиопрактика дыхания">
      <button type="button" id="play-audio" data-lazy-media-play>Слушать практику</button>
    </div>
    <div id="facade-video" data-lazy-media data-media-kind="video" data-media-src="/favicon.svg" data-media-poster="/assets/sunset-hero-640.webp" data-media-title="Видеопрактика фасций">
      <button type="button" id="play-video" data-lazy-media-play>Смотреть практику</button>
    </div>
  </main>
  <script src="/app.min.js" defer></script>
</body>
</html>`;

function startStaticServer() {
  return new Promise((resolvePromise) => {
    const server = createServer((req, res) => {
      const reqPath = decodeURIComponent((req.url || '/').split('?')[0]);
      if (reqPath === '/__e2e__/lazy-media.html') {
        res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' });
        res.end(LAZY_MEDIA_FIXTURE_HTML);
        return;
      }
      let filePath = join(ROOT, reqPath);
      if (existsSync(filePath) && statSync(filePath).isDirectory()) {
        filePath = join(filePath, 'index.html');
      }
      if (!filePath.startsWith(ROOT) || !existsSync(filePath) || statSync(filePath).isDirectory()) {
        res.writeHead(404, { 'Content-Type': 'text/plain; charset=utf-8' });
        res.end('Not found');
        return;
      }
      const ext = extname(filePath).toLowerCase();
      res.writeHead(200, { 'Content-Type': MIME_TYPES[ext] || 'application/octet-stream' });
      res.end(readFileSync(filePath));
    });
    server.listen(0, '127.0.0.1', () => {
      const addr = server.address();
      resolvePromise({ server, baseUrl: `http://127.0.0.1:${addr.port}` });
    });
  });
}

function caddyHttpsRequest(path, method = 'GET', body = null, extraHeaders = {}) {
  return new Promise((resolvePromise, rejectPromise) => {
    const payload = body ? Buffer.from(body, 'utf8') : null;
    const req = httpsRequest(
      {
        host: '127.0.0.1',
        port: Number(process.env.CADDY_HTTPS_PORT ?? 443),
        path,
        method,
        servername: 'olga.hara.center',
        rejectUnauthorized: false,
        headers: {
          Host: 'olga.hara.center',
          ...(payload ? { 'Content-Length': String(payload.length) } : {}),
          ...extraHeaders,
        },
      },
      (res) => {
        const chunks = [];
        res.on('data', (chunk) => chunks.push(chunk));
        res.on('end', () => {
          const bytes = Buffer.concat(chunks);
          resolvePromise({
            status: res.statusCode ?? 0,
            headers: res.headers,
            bytes,
            text: bytes.toString('utf8'),
          });
        });
      },
    );
    req.on('error', rejectPromise);
    if (payload) req.write(payload);
    req.end();
  });
}

function attachErrorCollectors(page) {
  const pageErrors = [];
  const consoleErrors = [];
  page.on('pageerror', (err) => pageErrors.push(err.message));
  page.on('console', (msg) => {
    if (msg.type() === 'error') {
      const text = msg.text();
      const locUrl = msg.location()?.url || '';
      const isThirdParty = locUrl.includes('clarity.ms') || locUrl.includes('c.bing.com') || text.includes('clarity.ms');
      if (!isThirdParty && !text.includes('ERR_NAME_NOT_RESOLVED') && !text.includes('ERR_NETWORK_CHANGED')) {
        consoleErrors.push(text);
      }
    }
  });
  return { pageErrors, consoleErrors };
}

describe('osancara.com comprehensive E2E flows & live stack', () => {
  let server;
  let baseUrl;
  let browser;

  before(async () => {
    const started = await startStaticServer();
    server = started.server;
    baseUrl = started.baseUrl;
    const launchOpts = { args: ['--no-sandbox', '--disable-gpu'] };
    if (existsSync(CHROME_PATH)) {
      launchOpts.executablePath = CHROME_PATH;
    }
    browser = await chromium.launch(launchOpts);
  });

  after(async () => {
    if (browser) await browser.close();
    if (server) {
      await new Promise((r) => server.close(r));
    }
  });

  test('1. Interactive breathing trainer modes, chime toggle, live countdown, pause & reset', async () => {
    const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 } });
    const page = await ctx.newPage();
    const { pageErrors, consoleErrors } = attachErrorCollectors(page);

    try {
      const res = await page.goto(`${baseUrl}/practices/bystryy-vozvrat-v-balans/`, { waitUntil: 'networkidle' });
      assert.equal(res?.status(), 200);

      const timer = page.locator('#breath-timer');
      await timer.locator('h2', { hasText: 'Таймер спокойного дыхания' }).waitFor();

      const phaseHeading = timer.locator('h3[aria-live="polite"]');
      assert.equal(await phaseHeading.innerText(), 'Без задержек — Спокойный вдох');
      assert.ok((await timer.innerText()).includes('Осталось: 4 сек.'));
      assert.ok((await timer.innerText()).includes('Завершено полных циклов: 0'));

      const mode478 = timer.locator('button.filter-pill', { hasText: '4-7-8' });
      await mode478.click();
      assert.equal(await mode478.getAttribute('aria-pressed'), 'true');
      assert.equal(await phaseHeading.innerText(), 'Дыхание 4-7-8 — Спокойный вдох носом');

      const modeBox = timer.locator('button.filter-pill', { hasText: '4-4-4-4' });
      await modeBox.click();
      assert.equal(await modeBox.getAttribute('aria-pressed'), 'true');
      assert.equal(await phaseHeading.innerText(), 'Дыхание «по квадрату» 4-4-4-4 — Ровный вдох');

      const soundBtn = timer.locator('button.filter-pill', { hasText: 'Звуковой сигнал:' });
      assert.equal(await soundBtn.getAttribute('aria-pressed'), 'false');
      await soundBtn.click();
      assert.equal(await soundBtn.getAttribute('aria-pressed'), 'true');
      assert.equal(await soundBtn.innerText(), 'Звуковой сигнал: вкл');
      await soundBtn.click();
      assert.equal(await soundBtn.getAttribute('aria-pressed'), 'false');

      // Start countdown, wait for at least 1 tick, pause, and reset
      const startPauseBtn = timer.locator('.detail-actions .btn-primary');
      const resetBtn = timer.locator('.detail-actions .btn-secondary', { hasText: 'Сбросить' });
      assert.equal(await startPauseBtn.innerText(), 'Старт');

      await startPauseBtn.click();
      assert.equal(await startPauseBtn.innerText(), 'Пауза');
      await page.waitForFunction(
        () => {
          const text = document.getElementById('breath-timer')?.innerText || '';
          return text.includes('Осталось: 3 сек.') || text.includes('Осталось: 2 сек.');
        },
        null,
        { timeout: 3000 },
      );

      await startPauseBtn.click();
      assert.equal(await startPauseBtn.innerText(), 'Старт');

      await resetBtn.click();
      assert.ok((await timer.innerText()).includes('Осталось: 4 сек.'));

      assert.deepEqual(pageErrors, []);
      assert.deepEqual(consoleErrors, []);
    } finally {
      await ctx.close();
    }
  });

  test('2. Homepage live catalog search, zero-result state, History/hash metadata & OpenGraph sync', async () => {
    const ctx = await browser.newContext({ viewport: { width: 1366, height: 900 } });
    const page = await ctx.newPage();
    const { pageErrors, consoleErrors } = attachErrorCollectors(page);

    try {
      await page.goto(`${baseUrl}/`, { waitUntil: 'networkidle' });
      const initialTitle = await page.title();

      // Live #catalog-search input filtering + zero-results #catalog-empty state + #catalog-clear recovery
      const searchInput = page.locator('#catalog-search');
      const emptyBox = page.locator('#catalog-empty');
      const clearBtn = page.locator('#catalog-clear');

      await searchInput.fill('меридианы');
      await page.waitForFunction(
        () => document.querySelectorAll('.lesson-card:not(.is-hidden)').length < 14,
        null,
        { timeout: 2000 },
      );
      const meridianVisible = await page.locator('#meridiany').evaluate((el) => !el.classList.contains('is-hidden'));
      assert.equal(meridianVisible, true);
      assert.equal(await clearBtn.evaluate((el) => el.classList.contains('is-hidden')), false);

      await searchInput.fill('несуществующий_запрос_9999');
      await page.waitForFunction(
        () => document.querySelectorAll('.lesson-card:not(.is-hidden)').length === 0,
        null,
        { timeout: 2000 },
      );
      assert.equal(await emptyBox.evaluate((el) => el.classList.contains('is-hidden')), false);

      await clearBtn.click();
      assert.equal(await page.locator('.lesson-card:not(.is-hidden)').count(), 14);
      assert.equal(await emptyBox.evaluate((el) => el.classList.contains('is-hidden')), true);

      // Section hash navigation updates <title>, <meta name="description">, og:title, og:description & restores on #top
      const anchorsToVerify = [
        ['#initiations', '17 квантовых инициаций'],
        ['#daily', '5 ежедневных телесных и дыхательных практик'],
        ['#format', 'Формат обучения и живые встречи'],
        ['#about', 'Об авторе курса — Ольга Санкара'],
        ['#faq', 'Частые вопросы'],
      ];
      for (const [hash, expectedTitlePart] of anchorsToVerify) {
        await page.goto(`${baseUrl}/${hash}`, { waitUntil: 'domcontentloaded' });
        await page.waitForFunction(title => document.title.includes(title), expectedTitlePart);
        const meta = await page.evaluate(() => ({
          title: document.title,
          desc: document.querySelector('meta[name="description"]')?.getAttribute('content') || '',
          ogTitle: document.querySelector('meta[property="og:title"]')?.getAttribute('content') || '',
          ogDesc: document.querySelector('meta[property="og:description"]')?.getAttribute('content') || '',
        }));
        assert.ok(meta.title.includes(expectedTitlePart), `Expected "${expectedTitlePart}" in "${meta.title}"`);
        assert.equal(meta.ogTitle, meta.title);
        assert.equal(meta.ogDesc, meta.desc);
      }

      // Returning to #top restores the homepage base title
      await page.goto(`${baseUrl}/#top`, { waitUntil: 'domcontentloaded' });
      await page.waitForFunction(title => document.title === title, initialTitle);
      assert.equal(await page.title(), initialTitle);

      // Verify Telegram PDF guide lead-magnet CTA on homepage
      const botLinks = await page.locator('a[href*="t.me/SankaraBot"]').all();
      assert.ok(botLinks.length >= 1, 'Expected Telegram PDF guide CTA link on homepage');
      for (const link of botLinks) {
        assert.equal(await link.getAttribute('rel'), 'noopener noreferrer');
      }

      assert.deepEqual(pageErrors, []);
      assert.deepEqual(consoleErrors, []);
    } finally {
      await ctx.close();
    }
  });

  test('3. Multi-page body-systems diagnostic quiz journey (/ -> fascia recommendation -> lesson & /start/)', async () => {
    const ctx = await browser.newContext({ viewport: { width: 1280, height: 900 } });
    const page = await ctx.newPage();
    const { pageErrors, consoleErrors } = attachErrorCollectors(page);

    try {
      await page.goto(`${baseUrl}/`, { waitUntil: 'networkidle' });
      const homeQuiz = page.locator('#body-quiz');
      await homeQuiz.scrollIntoViewIfNeeded();
      await homeQuiz.locator('h2', { hasText: 'Какая система тела требует внимания прямо сейчас?' }).waitFor();

      const quizBars = homeQuiz.locator('.filter-bar');
      assert.equal(await quizBars.count(), 6);
      const resultBox = homeQuiz.locator('[aria-live="polite"]');

      // Partial completion (3 of 6)
      const fasciaChoices = [1, 3, 2, 2, 1, 2];
      for (let idx = 0; idx < 3; idx += 1) {
        await quizBars.nth(idx).locator('.filter-pill').nth(fasciaChoices[idx]).click();
      }
      assert.ok((await resultBox.innerText()).includes('Отвечено: 3 из 6'));

      // Complete remaining 3 answers -> fascia primary + bones secondary + /test-sistemy-tela/ cross-link
      for (let idx = 3; idx < fasciaChoices.length; idx += 1) {
        await quizBars.nth(idx).locator('.filter-pill').nth(fasciaChoices[idx]).click();
      }
      const recText = await resultBox.innerText();
      assert.ok(recText.includes('Главный фокус: Фасции и «слепые зоны» тела'), `Unexpected result: ${recText}`);
      assert.ok(recText.includes('Дополнительный фокус: Костная система и телесная опора'));
      assert.equal(await resultBox.locator('a[href="/test-sistemy-tela/"]').count(), 1);

      // Follow the recommended fascia lesson link end-to-end
      await Promise.all([
        page.waitForURL('**/lessons/fastsii-i-slepye-zony/'),
        resultBox.locator('a[href="/lessons/fastsii-i-slepye-zony/"]').click(),
      ]);
      const h1Text = await page.locator('h1').innerText();
      assert.ok(h1Text.toLowerCase().includes('фасци'), `Expected fascia H1, got: ${h1Text}`);

      // Verify /start/ route also mounts the 6-question body quiz cleanly
      const startRes = await page.goto(`${baseUrl}/start/`, { waitUntil: 'networkidle' });
      assert.equal(startRes?.status(), 200);
      assert.equal(await page.locator('#body-quiz .filter-bar').count(), 6);

      assert.deepEqual(pageErrors, []);
      assert.deepEqual(consoleErrors, []);
    } finally {
      await ctx.close();
    }
  });

  test('4. Lazy media facades (audio/video click-to-mount) and IntersectionObserver deferred media', async () => {
    const ctx = await browser.newContext({ viewport: { width: 1024, height: 768 } });
    const page = await ctx.newPage();
    const { pageErrors, consoleErrors } = attachErrorCollectors(page);

    try {
      await page.goto(`${baseUrl}/__e2e__/lazy-media.html`, { waitUntil: 'networkidle' });

      // IntersectionObserver should promote data-src -> src on visible <audio> and <source>
      await page.waitForFunction(
        () => document.getElementById('deferred-audio')?.getAttribute('src') === '/favicon.svg',
        null,
        { timeout: 2000 },
      );
      const sourceSrc = await page.locator('#deferred-audio source').getAttribute('src');
      assert.equal(sourceSrc, '/favicon.svg');

      // Click audio facade -> mounts <audio controls preload="none"> and hides trigger button
      await page.click('#play-audio');
      assert.equal(await page.locator('#facade-audio audio[controls][preload="none"]').count(), 1);
      assert.equal(
        await page.locator('#facade-audio audio').getAttribute('aria-label'),
        'Аудиопрактика дыхания',
      );
      assert.equal(await page.locator('#play-audio').evaluate((el) => el.classList.contains('is-hidden')), true);

      // Click video facade -> mounts <video controls preload="none" playsinline poster="...">
      await page.click('#play-video');
      assert.equal(await page.locator('#facade-video video[controls][preload="none"]').count(), 1);
      assert.equal(
        await page.locator('#facade-video video').getAttribute('poster'),
        '/assets/sunset-hero-640.webp',
      );
      assert.equal(await page.locator('#play-video').evaluate((el) => el.classList.contains('is-hidden')), true);

      assert.deepEqual(pageErrors, []);
      assert.deepEqual(consoleErrors, []);
    } finally {
      await ctx.close();
    }
  });

  test('5. Full sitemap crawl, canonical parity & Schema.org JSON-LD graph integrity', async () => {
    const sitemapRes = await fetch(`${baseUrl}/sitemap.xml`);
    assert.equal(sitemapRes.status, 200);
    const sitemapXml = await sitemapRes.text();
    const locs = Array.from(sitemapXml.matchAll(/<loc>([^<]+)<\/loc>/g), (m) => m[1]);
    assert.equal(locs.length, 64, `Expected 64 URLs in sitemap.xml, found ${locs.length}`);
    assert.equal(new Set(locs).size, locs.length, 'Duplicate URLs in sitemap.xml');
    assert.ok(locs.includes(`${PUBLIC_ORIGIN}/articles/`), 'Missing articles hub');

    let courseDetailCount = 0;
    let lessonDetailCount = 0;
    let articleDetailCount = 0;
    let practiceDetailCount = 0;

    for (const loc of locs) {
      assert.ok(loc.startsWith(PUBLIC_ORIGIN), `Unexpected origin in sitemap loc: ${loc}`);
      const pathname = loc.slice(PUBLIC_ORIGIN.length) || '/';
      const res = await fetch(`${baseUrl}${pathname}`);
      assert.equal(res.status, 200, `Expected 200 for sitemap route ${pathname}`);
      const html = await res.text();

      const canonicalMatch = html.match(/<link\s+rel="canonical"\s+href="([^"]+)"/i);
      assert.equal(canonicalMatch?.[1], loc, `Canonical mismatch on ${pathname}`);
      assert.ok(/<link\s+[^>]*rel="author"[^>]*href="\/humans\.txt"/i.test(html), `Missing /humans.txt author link on ${pathname}`);

      const ldBlocks = Array.from(
        html.matchAll(/<script\s+type="application\/ld\+json">([\s\S]*?)<\/script>/gi),
        (m) => m[1],
      );
      assert.ok(ldBlocks.length >= 1, `Missing JSON-LD block on ${pathname}`);

      const allNodes = [];
      for (const rawBlock of ldBlocks) {
        const parsed = JSON.parse(rawBlock);
        const nodes = Array.isArray(parsed['@graph']) ? parsed['@graph'] : [parsed];
        allNodes.push(...nodes);
      }
      const types = new Set(
        allNodes.flatMap((n) => (Array.isArray(n['@type']) ? n['@type'] : [n['@type']])).filter(Boolean),
      );

      if (pathname === '/about/') {
        const person = allNodes.find((n) => n['@type'] === 'Person')
          || allNodes.find((n) => n['@type'] === 'ProfilePage')?.mainEntity;
        assert.ok(person, 'Expected Person schema on /about/');
        assert.ok(Array.isArray(person.sameAs) && person.sameAs.length >= 1, 'Expected Person.sameAs on /about/');
      } else if (pathname === '/faq/') {
        const faqNode = allNodes.find((n) => n['@type'] === 'FAQPage');
        assert.ok(faqNode && Array.isArray(faqNode.mainEntity) && faqNode.mainEntity.length >= 5, 'Expected FAQPage on /faq/');
      } else if (/^\/courses\/[^/]+\/$/.test(pathname)) {
        courseDetailCount += 1;
        assert.ok(types.has('Course'), `Expected Course schema on ${pathname}`);
      } else if (pathname === '/articles/') {
        assert.ok(types.has('CollectionPage'), 'Expected CollectionPage schema on /articles/');
      } else if (/^\/articles\/[^/]+\/$/.test(pathname)) {
        articleDetailCount += 1;
        assert.ok(types.has('Article'), `Expected Article schema on ${pathname}`);
      } else if (/^\/lessons\/[^/]+\/$/.test(pathname)) {
        lessonDetailCount += 1;
        assert.ok(types.has('LearningResource') || types.has('Course'), `Expected LearningResource/Course on ${pathname}`);
      } else if (/^\/practices\/[^/]+\/$/.test(pathname)) {
        practiceDetailCount += 1;
        const howTo = allNodes.find((n) => n['@type'] === 'HowTo');
        assert.ok(howTo && Array.isArray(howTo.step) && howTo.step.length >= 3, `Expected >=3 HowTo steps on ${pathname}`);
      }
    }

    assert.equal(courseDetailCount, 3);
    assert.equal(articleDetailCount, 4);
    assert.equal(lessonDetailCount, 24);
    assert.equal(practiceDetailCount, 5);
  });

  test('6. Live Remote MCP server E2E (health, initialize, 11 tools, search, lesson, body assessment, resources & prompts)', async () => {
    const healthRes = await fetch(`${MCP_LOCAL_URL}/mcp/health`);
    assert.equal(healthRes.status, 200);
    const health = await healthRes.json();
    assert.equal(health.status, 'ok');
    assert.equal(health.service, 'olga-mcp');
    assert.equal(health.stats.lessons, 14);
    assert.equal(health.stats.daily_practices, 5);

    async function rpc(id, method, params = {}) {
      const res = await fetch(`${MCP_LOCAL_URL}/mcp`, {
        method: 'POST',
        headers: {
          'Content-Type': 'application/json',
          Accept: 'application/json, text/event-stream',
        },
        body: JSON.stringify({ jsonrpc: '2.0', id, method, params }),
      });
      assert.equal(res.status, 200, `Expected 200 for RPC ${method}`);
      const payload = await res.json();
      assert.equal(payload.error, undefined, `Unexpected RPC error on ${method}: ${JSON.stringify(payload.error)}`);
      return payload.result;
    }

    const initResult = await rpc(1, 'initialize', {
      protocolVersion: '2025-03-26',
      capabilities: {},
      clientInfo: { name: 'olga-e2e', version: '1.0.0' },
    });
    assert.ok(initResult.capabilities.tools);
    assert.ok(initResult.capabilities.resources);
    assert.ok(initResult.capabilities.prompts);

    const toolsList = await rpc(2, 'tools/list');
    assert.equal(toolsList.tools.length, 11);

    const searchCall = await rpc(3, 'tools/call', {
      name: 'search',
      arguments: { query: 'практики для работы с фасциями', limit: 5 },
    });
    const searchData = JSON.parse(searchCall.content[0].text);
    assert.ok(Array.isArray(searchData.results) && searchData.results.length >= 1);
    assert.ok(
      searchData.results.some((r) => String(r.url || '').includes('fastsii-i-slepye-zony')),
      `Expected fascia lesson in live MCP search results: ${JSON.stringify(searchData.results)}`,
    );

    const lessonCall = await rpc(4, 'tools/call', {
      name: 'get_lesson',
      arguments: { lesson: 'fastsii-i-slepye-zony' },
    });
    const lessonData = JSON.parse(lessonCall.content[0].text);
    assert.equal(lessonData.slug, 'fastsii-i-slepye-zony');

    const assessCall = await rpc(5, 'tools/call', {
      name: 'assess_body_system',
      arguments: { symptoms: 'зажимы в плечах и слепые зоны фасций' },
    });
    const assessData = JSON.parse(assessCall.content[0].text);
    assert.ok(assessData.disclaimer || JSON.stringify(assessData).includes('врач'));

    const resourcesList = await rpc(6, 'resources/list');
    assert.ok(resourcesList.resources.length >= 2);

    const promptsList = await rpc(7, 'prompts/list');
    assert.ok(promptsList.prompts.length >= 1);
  });

  test('7. Live Caddy HTTPS reverse-proxy E2E (CSP SHA-256 parity, internal path 404 blocks, 301/302 redirects & /mcp proxy)', async () => {
    const home = await caddyHttpsRequest('/');
    assert.equal(home.status, 200);
    const csp = String(home.headers['content-security-policy'] || '');
    assert.ok(csp.includes("default-src 'self'"), `Missing CSP header: ${csp}`);
    assert.equal(home.headers['x-content-type-options'], 'nosniff');
    assert.ok(String(home.headers['strict-transport-security'] || '').includes('max-age='));

    assert.doesNotMatch(csp, /'unsafe-inline'/);
    assert.match(csp, /(?:^|;)\s*style-src\s+[^;]*'self'/);
    assert.doesNotMatch(home.text, /<style\b/i);
    const style = home.text.match(/<link rel="stylesheet" href="(\/home\.min\.css\?v=([a-f0-9]{12}))" integrity="([^"]+)">/);
    assert.ok(style, 'Expected versioned homepage stylesheet with Subresource Integrity');
    const css = await caddyHttpsRequest(style[1]);
    assert.equal(css.status, 200);
    assert.match(css.headers['content-type'], /^text\/css\b/);
    const digest = createHash('sha256').update(css.bytes).digest();
    assert.equal(style[2], digest.toString('hex').slice(0, 12));
    assert.equal(style[3], 'sha256-' + digest.toString('base64'));

    const clarity = home.text.match(/<script type="text\/javascript">([\s\S]*?)<\/script>/);
    assert.ok(clarity, 'Expected the inline Clarity script');
    const scriptHash = createHash('sha256').update(clarity[1]).digest('base64');
    const scriptPolicy = csp.match(/(?:^|;)\s*script-src\s+([^;]+)/)?.[1];
    assert.ok(scriptPolicy?.includes(`'sha256-${scriptHash}'`), 'Missing Clarity hash in script-src');

    // Internal files/directories must be blocked with 404 by Caddy
    for (const blockedPath of ['/mcp-server/server.mjs', '/mcp-server/site.sql', '/data/catalog.sql', '/scripts/telegram-bot-rs/schema.sql', '/package.json', '/scripts/ci/src/bin/lint.rs']) {
      const blockedRes = await caddyHttpsRequest(blockedPath);
      assert.equal(blockedRes.status, 404, `Expected Caddy 404 on internal path ${blockedPath}`);
    }

    // Permanent 301 redirects for legacy lesson & initiation slugs + 302 PDF guide redirect
    const legacyLesson = await caddyHttpsRequest('/lessons/lesson-6');
    assert.equal(legacyLesson.status, 301);
    assert.equal(legacyLesson.headers.location, '/lessons/fastsii-i-slepye-zony/');

    const legacyInit = await caddyHttpsRequest('/initiations/space-1');
    assert.equal(legacyInit.status, 301);
    assert.equal(legacyInit.headers.location, '/initiations/golubaya-luna/');

    const pdfRedir = await caddyHttpsRequest('/guides/5-ezhednevnyh-praktik.pdf');
    assert.equal(pdfRedir.status, 302);
    assert.equal(pdfRedir.headers.location, '/#daily');

    // Caddy /mcp CORS preflight & reverse-proxy health endpoint
    const mcpOptions = await caddyHttpsRequest('/mcp', 'OPTIONS');
    assert.equal(mcpOptions.status, 204);
    assert.equal(mcpOptions.headers['access-control-allow-origin'], '*');

    const mcpHealth = await caddyHttpsRequest('/mcp/health');
    assert.equal(mcpHealth.status, 200);
    assert.equal(mcpHealth.headers['x-robots-tag'], 'noindex, nofollow');
    const mcpHealthJson = JSON.parse(mcpHealth.text);
    assert.equal(mcpHealthJson.status, 'ok');
  });
});
