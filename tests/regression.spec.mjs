import assert from 'node:assert/strict';
import { existsSync } from 'node:fs';
import { mkdir, readFile, stat } from 'node:fs/promises';
import { createServer } from 'node:http';
import { extname, join, relative, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright-core';
import { loadSiteContentFromDb } from '../mcp-server/db.mjs';

const ROOT = process.env.OLGA_TEST_ROOT
  ? resolve(process.env.OLGA_TEST_ROOT)
  : fileURLToPath(new URL('../', import.meta.url));
const PUBLIC_URL = 'http://osancara.com';
const { catalog, authorProfile, copy } = await loadSiteContentFromDb();
const telegramAccounts = [catalog.contact.telegramUrl, authorProfile.telegramBotUrl].map(value => new URL(value));
const SCREENSHOT_DIR = process.env.SCREENSHOT_DIR;
const SCREENSHOTS_ONLY = process.env.SCREENSHOTS_ONLY === '1';
const CHROME_PATH = process.env.CHROME_PATH
  || (existsSync('/usr/bin/google-chrome') ? '/usr/bin/google-chrome' : undefined);
const DESKTOP = { width: 1440, height: 900 };
const MOBILE_390 = { width: 390, height: 844 };

const MIME_TYPES = {
  '.avif': 'image/avif',
  '.css': 'text/css; charset=utf-8',
  '.html': 'text/html; charset=utf-8',
  '.js': 'application/javascript; charset=utf-8',
  '.png': 'image/png',
  '.svg': 'image/svg+xml',
  '.txt': 'text/plain; charset=utf-8',
  '.webp': 'image/webp',
  '.json': 'application/json',
  '.pdf': 'application/pdf',
  '.xml': 'application/xml; charset=utf-8',
};

async function serveFile(req, res) {
  const requestUrl = new URL(req.url, 'http://localhost');
  const pathname = decodeURIComponent(requestUrl.pathname);
  const localPath = pathname.endsWith('/') ? pathname + 'index.html' : pathname;
  const file = resolve(ROOT, '.' + localPath);
  const contentType = MIME_TYPES[extname(file)];
  if (relative(ROOT, file).split(sep)[0] === '..' || !contentType) {
    res.writeHead(404).end();
    return;
  }
  try {
    const body = await readFile(file);
    res.writeHead(200, { 'Content-Type': contentType }).end(body);
  } catch (error) {
    if (error.code !== 'ENOENT' && error.code !== 'EISDIR') throw error;
    res.writeHead(404).end();
  }
}

async function startServer() {
  const server = createServer((req, res) => {
    serveFile(req, res).catch((error) => {
      console.error(error);
      res.writeHead(500).end();
    });
  });
  await new Promise((start, reject) => {
    server.once('error', reject);
    server.listen(0, '127.0.0.1', start);
  });
  return { server, baseUrl: 'http://127.0.0.1:' + server.address().port };
}

async function isolateAnalytics(context) {
  await context.route(/^https:\/\/(?:[^/]+\.)?clarity\.ms\//, route =>
    route.fulfill({ contentType: 'application/javascript', body: '' }));
}

async function openPage(browser, baseUrl, viewport, mobile = {}) {
  const context = await browser.newContext({
    baseURL: baseUrl,
    viewport,
    locale: 'ru-RU',
    colorScheme: 'light',
    reducedMotion: 'reduce',
    ...mobile,
  });
  await isolateAnalytics(context);
  const page = await context.newPage();
  const errors = [];
  page.on('pageerror', (error) => errors.push(error.message));
  page.on('console', (message) => {
    if (message.type() === 'error') errors.push(message.text());
  });
  page.on('requestfailed', (request) => {
    const url = new URL(request.url());
    if (url.origin !== baseUrl) return;
    const reason = request.failure()?.errorText;
    // Navigation can cancel lazy image or favicon fetches. Images are also verified with decode().
    const isImage = request.resourceType() === 'image' || url.pathname === '/favicon.svg';
    if (isImage && reason === 'net::ERR_ABORTED') return;
    errors.push(request.url() + ': ' + reason);
  });
  page.on('response', (response) => {
    if (new URL(response.url()).origin === baseUrl && response.status() >= 400) {
      errors.push(response.status() + ' ' + response.url());
    }
  });
  return { page, context, errors };
}

async function checkOverflow(page, label) {
  const layout = await page.evaluate(() => ({
    viewport: window.innerWidth,
    content: document.documentElement.scrollWidth,
  }));
  assert.ok(layout.content <= layout.viewport, 'Horizontal overflow on ' + label + ': ' + JSON.stringify(layout));
}

async function checkImages(page) {
  for (const image of await page.locator('main img').all()) {
    await image.scrollIntoViewIfNeeded();
    const info = await image.evaluate(async (img) => {
      await img.decode();
      return {
        src: img.currentSrc,
        loaded: img.complete && img.naturalWidth > 0,
        alt: img.hasAttribute('alt'),
        width: Number(img.getAttribute('width')),
        height: Number(img.getAttribute('height')),
      };
    });
    assert.ok(info.loaded && info.alt && info.width > 0 && info.height > 0, 'Invalid image: ' + JSON.stringify(info));
  }
}

async function screenshot(page, name, fullPage = true) {
  if (fullPage) {
    // The lazy quiz changes the document height once its module loads.
    const quiz = page.locator('[data-body-quiz]');
    await quiz.scrollIntoViewIfNeeded();
    await quiz.getByRole('button').first().waitFor();
  }
  await page.evaluate(() => window.scrollTo(0, 0));
  await page.screenshot({ path: join(SCREENSHOT_DIR, name + '-fold.png'), animations: 'disabled' });
  if (fullPage) {
    await page.screenshot({ path: join(SCREENSHOT_DIR, name + '-full.png'), animations: 'disabled', fullPage: true });
  }
}

async function captureScreenshots(browser, baseUrl) {
  await mkdir(SCREENSHOT_DIR, { recursive: true });
  const desktop = await openPage(browser, baseUrl, DESKTOP);
  await desktop.page.goto('/');
  await checkImages(desktop.page);
  await screenshot(desktop.page, 'desktop-1440');
  await desktop.context.close();

  const mobile = await openPage(browser, baseUrl, MOBILE_390, { isMobile: true, hasTouch: true, deviceScaleFactor: 2 });
  await mobile.page.goto('/');
  await checkImages(mobile.page);
  await screenshot(mobile.page, 'mobile-390');
  await mobile.page.goto('/lessons/fastsii-i-slepye-zony/');
  await screenshot(mobile.page, 'mobile-390-detail', false);
  await mobile.context.close();
}

// The homepage imports the holiday module after load. Let its stylesheet
// finish before the next navigation so the browser does not cancel either request.
async function waitForHomeEffects(page) {
  await page.waitForFunction(() =>
    Boolean(document.querySelector('.holiday-toggle') && document.querySelector('link[data-holiday-css]')?.sheet));
}

async function checkRoute(page, url, routes) {
  const { pathname } = new URL(url);
  const response = await page.goto(pathname);
  assert.equal(response?.status(), 200, pathname);
  if (pathname === '/') await waitForHomeEffects(page);
  assert.equal(await page.getByRole('main').count(), 1, pathname);
  assert.equal(await page.getByRole('heading', { level: 1 }).count(), 1, pathname);
  assert.equal(await page.locator('link[rel="canonical"]').getAttribute('href'), url);
  await checkOverflow(page, pathname);
  await checkImages(page);

  if (['/courses/', '/lessons/', '/articles/', '/initiations/', '/practices/'].includes(pathname)) {
    const expected = routes.filter((route) => route !== pathname && route.startsWith(pathname));
    const links = await page.locator('main a.hub-card').evaluateAll((anchors) => anchors.map((anchor) => anchor.pathname));
    assert.deepEqual(links.sort(), expected.sort(), 'Catalog links on ' + pathname);
  }

  const links = await page.locator('a[href^="https://t.me/"]').all();
  if (pathname === '/' || pathname === '/contact/' || /^\/initiations\/[^/]+\/$/.test(pathname)) {
    assert.ok(links.length > 0, 'Missing Telegram link on ' + pathname);
  }
  for (const link of links) {
    const url = new URL(await link.getAttribute('href'));
    assert.ok(telegramAccounts.some(account => account.origin === url.origin && account.pathname.toLowerCase() === url.pathname.toLowerCase()), pathname);
    assert.equal(await link.getAttribute('target'), '_blank', pathname);
    assert.match(await link.getAttribute('rel'), /\bnoopener\b/, pathname);
    assert.match(await link.getAttribute('rel'), /\bnoreferrer\b/, pathname);
  }
}

async function checkSearchAndFilters(page) {
  const visible = page.locator('.lesson-card:visible');
  const controls = page.locator('#catalog-controls');
  const homeSearch = page.getByRole('searchbox', { name: 'Найдите практику под ваш запрос' });
  const catalogSearch = controls.getByRole('searchbox');
  const activeElement = () => page.evaluate(() => document.activeElement?.id);

  await page.goto('/');
  assert.equal(await page.locator('.lesson-card').count(), 14);
  assert.equal(await page.locator('.init-list li').count(), 17);
  assert.equal(await page.locator('.daily-card').count(), 5);
  await homeSearch.fill('  ФАСЦИИ  ');
  await homeSearch.press('Enter');
  assert.match(await catalogSearch.inputValue(), /ФАСЦИИ/);
  assert.equal(await activeElement(), 'catalog-count');
  assert.equal(await page.locator('#fastsii-i-slepye-zony').isVisible(), true);
  assert.equal(await page.locator('#telo-mudraya-sistema').isVisible(), false);

  await catalogSearch.fill('zzzz-no-match');
  await page.locator('#catalog-empty').waitFor();
  assert.equal(await visible.count(), 0);
  await controls.getByRole('button', { name: 'Очистить поиск' }).click();
  assert.equal(await catalogSearch.inputValue(), '');
  assert.equal(await activeElement(), 'catalog-search');
  assert.equal(await visible.count(), 14);

  for (const category of ['intro', 'energy', 'systems', 'mind']) {
    const topic = page.locator('.topic-card[data-filter="' + category + '"]');
    await topic.press('Enter');
    assert.equal(await topic.getAttribute('aria-pressed'), 'true');
    const others = page.locator('.lesson-card:visible:not([data-category="' + category + '"])');
    assert.equal(await others.count(), 0, category);
    assert.ok(await visible.count() > 0, category);
  }

  const shortcut = page.locator('.home-shortcut[href="#telo-mudraya-sistema"]');
  await shortcut.click();
  await page.waitForURL('**/#telo-mudraya-sistema');
  await page.locator('#telo-mudraya-sistema details[open]').waitFor();
  assert.equal(await visible.count(), 14);
  await page.waitForFunction(() => {
    const target = document.querySelector('#telo-mudraya-sistema');
    const header = document.querySelector('.site-header');
    const top = target.getBoundingClientRect().top;
    return top >= header.getBoundingClientRect().bottom - 1 && top < window.innerHeight;
  });

  await page.locator('.topic-card[data-filter="systems"]').click();
  await controls.getByRole('button', { name: 'Все разделы' }).click();
  assert.equal(await visible.count(), 14);
  await controls.getByRole('button', { name: 'Развернуть все описания' }).click();
  assert.equal(await page.locator('.lesson-card details[open]').count(), 14);
  await controls.getByRole('button', { name: 'Свернуть все описания' }).click();
  assert.equal(await page.locator('.lesson-card details[open]').count(), 0);

  await page.goto('/about/');
  await page.goto('/#fastsii-i-slepye-zony');
  await page.locator('#fastsii-i-slepye-zony details[open]').waitFor();
}

async function checkKeyboardNav(page) {
  await page.goto('/');
  await waitForHomeEffects(page);
  const nav = page.getByRole('navigation', { name: 'Навигация по разделам' });
  await nav.getByRole('link', { name: 'Курсы', exact: true }).press('Enter');
  await page.waitForURL('**/courses/');
  await page.locator('main a[href="/courses/cherez-telo/"]').press('Enter');
  await page.waitForURL('**/courses/cherez-telo/');
  await page.getByRole('link', { name: 'Перейти к поиску практик' }).press('Enter');
  await page.waitForURL('**/#practice-search');
  await page.waitForFunction(() => document.title.startsWith('Поиск телесных и дыхательных практик'));
}

async function checkMobileNav(page, viewport) {
  const nav = page.getByRole('navigation', { name: 'Навигация по разделам' });
  const links = await nav.getByRole('link').all();
  const targets = [...links, ...await page.locator('.header-search, .nav-cta').all()];
  assert.equal(links.length, 7);
  const rows = await nav.locator('a').evaluateAll(items =>
    new Set(items.map(item => item.offsetTop)).size);
  assert.ok(rows <= 2, 'Too many navigation rows at ' + viewport.width);
  await nav.getByRole('link', { name: 'Статьи', exact: true }).tap();
  await page.waitForURL('**/articles/');
  assert.equal(await page.locator('main a.hub-card').count(), 4);
  await checkOverflow(page, '/articles/ at ' + viewport.width);
  for (const link of targets) {
    const box = await link.boundingBox();
    const label = (await link.getAttribute('aria-label')) || (await link.innerText());
    assert.ok(box && box.width >= 24 && box.height >= 24, label + ' tap target at ' + viewport.width);
    assert.ok(box.y >= 0 && box.y + box.height <= viewport.height, label + ' is outside mobile viewport');
  }

  await nav.getByRole('link', { name: 'Инициации', exact: true }).tap();
  await page.waitForURL('**/initiations/');
  await checkOverflow(page, '/initiations/ at ' + viewport.width);
  await nav.getByRole('link', { name: 'Главная', exact: true }).tap();
  await page.waitForURL((url) => url.pathname === '/');
  await waitForHomeEffects(page);
}

async function checkHero(page, maxWidth) {
  const hero = page.locator('.hero-photo');
  assert.notEqual(await hero.getAttribute('loading'), 'lazy');
  assert.equal(await hero.getAttribute('fetchpriority'), 'high');
  const image = await hero.evaluate(async (img) => {
    await img.decode();
    const picture = img.closest('picture');
    const sources = [...picture.querySelectorAll('source, img')];
    const candidates = sources.flatMap((source) => (source.getAttribute('srcset') || '').split(','));
    const candidate = candidates.map((item) => item.trim().split(/\s+/)).find(([url]) =>
      url && new URL(url, document.baseURI).href === img.currentSrc);
    return { source: img.currentSrc, width: Number.parseInt(candidate?.[1], 10) };
  });
  assert.match(image.source, /\.avif$/, 'Hero should use AVIF in Chromium');
  assert.ok(image.width > 0 && image.width <= maxWidth, 'Unexpected hero candidate: ' + JSON.stringify(image));
  return image.source;
}

async function main() {
  if (SCREENSHOTS_ONLY && !SCREENSHOT_DIR) throw new Error('SCREENSHOTS_ONLY requires SCREENSHOT_DIR');
  const { server, baseUrl } = await startServer();
  try {
    const browser = await chromium.launch({ executablePath: CHROME_PATH, args: ['--no-sandbox', '--disable-gpu'] });
    try {
      if (SCREENSHOT_DIR) await captureScreenshots(browser, baseUrl);
      if (!SCREENSHOTS_ONLY) {
        await checkDefaultSite(browser, baseUrl);
        await checkSite(browser, baseUrl);
      }
    } finally {
      await browser.close();
    }

  } finally {
    await new Promise((resolvePromise) => server.close(resolvePromise));
  }
}

async function checkDefaultSite(browser, baseUrl) {
  const shotDir = SCREENSHOT_DIR ?? join(ROOT, 'test-results', 'screenshots');
  await mkdir(shotDir, { recursive: true });
    // 1. Desktop 1440x900: navigation, lessons, search, filters, anchors, images, Telegram links
    const deskCtx = await browser.newContext({ viewport: { width: 1440, height: 900 } });
    await isolateAnalytics(deskCtx);
    const page = await deskCtx.newPage();
    const pageErrors = [];
    const firstPartyErrors = [];
    page.on('pageerror', (err) => pageErrors.push(err.message));
    page.on('console', (msg) => {
      if (msg.type() === 'error') {
        const text = msg.text();
        const locUrl = msg.location()?.url || '';
        const isThirdParty = locUrl.includes('clarity.ms') || locUrl.includes('c.bing.com') || text.includes('clarity.ms');
        if (!isThirdParty && !text.includes('ERR_NAME_NOT_RESOLVED') && !text.includes('ERR_NETWORK_CHANGED')) {
          firstPartyErrors.push(text);
        }
      }
    });

    await page.goto(`${baseUrl}/`, { waitUntil: 'networkidle' });
    await page.screenshot({ path: join(shotDir, 'desktop-1440-fold.png') });
    await page.screenshot({ path: join(shotDir, 'desktop-1440-full.png'), fullPage: true });

    assert.equal(await page.locator('.lesson-card').count(), 14, 'Expected 14 lessons');
    assert.equal(await page.locator('.init-list li').count(), 17, 'Expected 17 initiations');
    assert.equal(await page.locator('.daily-card').count(), 5, 'Expected 5 daily practices');

    // Verify all images loaded cleanly & desktop hero is AVIF
    const deskImgs = await page.evaluate(() => {
      const hero = document.querySelector('.hero-photo');
      const all = Array.from(document.querySelectorAll('img')).map((img) => ({
        src: img.currentSrc || img.src,
        complete: img.complete,
        naturalWidth: img.naturalWidth,
      }));
      const featuredBoxes = Array.from(document.querySelectorAll('.featured-card')).map((el) => {
        const r = el.getBoundingClientRect();
        return { w: Math.round(r.width), h: Math.round(r.height) };
      });
      return { heroSrc: hero?.currentSrc, all, featuredBoxes };
    });
    assert.ok(deskImgs.heroSrc.endsWith('.avif'), `Expected AVIF hero on desktop, got ${deskImgs.heroSrc}`);
    for (const box of deskImgs.featuredBoxes) {
      assert.ok(box.w > 280 && box.h >= 150, `Unexpected featured card box on desktop: ${JSON.stringify(box)}`);
    }

    // Category filters
    await page.click('.topic-card[data-filter="systems"]');
    assert.equal(await page.locator('.lesson-card:not(.is-hidden)').count(), 6);
    await page.click('.topic-card[data-filter="intro"]');
    assert.equal(await page.locator('.lesson-card:not(.is-hidden)').count(), 3);
    await page.click('.filter-pill[data-filter="all"]');
    assert.equal(await page.locator('.lesson-card:not(.is-hidden)').count(), 14);
    await page.click('.topic-card[data-filter="systems"]');
    assert.equal(await page.locator('.lesson-card:not(.is-hidden)').count(), 6);

    // Clicking anchor to hidden lesson reveals & clears filter cleanly
    await page.click('.home-shortcut[href="#telo-mudraya-sistema"]');
    await page.waitForTimeout(100);
    const introHidden = await page.locator('#telo-mudraya-sistema').evaluate((el) => el.classList.contains('is-hidden'));
    assert.equal(introHidden, false);

    // Search via home search & clear
    await page.fill('#home-search-query', 'фасции');
    await page.click('.home-search-submit');
    assert.ok((await page.locator('.lesson-card:not(.is-hidden)').count()) >= 1);
    const hasLesson6 = await page.locator('#fastsii-i-slepye-zony').evaluate((el) => !el.classList.contains('is-hidden'));
    assert.equal(hasLesson6, true);
    await page.click('#catalog-clear');
    assert.equal(await page.locator('.lesson-card:not(.is-hidden)').count(), 14);

    // Toggle all expand/collapse
    await page.click('#toggle-all');
    assert.equal(await page.locator('#fastsii-i-slepye-zony details').evaluate((el) => el.open), true);
    await page.click('#toggle-all');
    assert.equal(await page.locator('#fastsii-i-slepye-zony details').evaluate((el) => el.open), false);

    // Direct anchor hash reveal & unique section metadata via History/hash sync
    await page.goto(`${baseUrl}/#fastsii-i-slepye-zony`, { waitUntil: 'networkidle' });
    assert.equal(await page.locator('#fastsii-i-slepye-zony details').evaluate((el) => el.open), true);

    const seenTitles = new Set();
    const seenDescs = new Set();
    for (const hash of ['#daily', '#faq', '#catalog']) {
      await page.goto(`${baseUrl}/${hash}`, { waitUntil: 'domcontentloaded' });
      const meta = await page.evaluate(() => ({
        title: document.title,
        desc: document.querySelector('meta[name="description"]')?.getAttribute('content') || '',
      }));
      assert.ok(meta.title.length >= 30, `Short title for ${hash}: ${meta.title}`);
      assert.ok(meta.desc.length >= 70, `Short description for ${hash}: ${meta.desc}`);
      seenTitles.add(meta.title);
      seenDescs.add(meta.desc);
    }
    assert.equal(seenTitles.size, 3, 'Expected unique <title> for #daily, #faq, and #catalog');
    assert.equal(seenDescs.size, 3, 'Expected unique <meta description> for #daily, #faq, and #catalog');

    // Telegram links security attributes
    const tgLinks = await page.locator(`a[href="${catalog.contact.telegramUrl}"]`).all();
    assert.ok(tgLinks.length >= 1);
    for (const link of tgLinks) {
      assert.equal(await link.getAttribute('target'), '_blank');
      assert.equal(await link.getAttribute('rel'), 'noopener noreferrer');
    }

    // Navigate all primary nav hubs & sample detail pages
    const routesToCheck = [
      '/courses/',
      '/courses/cherez-telo/',
      '/courses/cherez-otnosheniya/',
      '/courses/koridor-solntsestoyaniya/',
      '/lessons/',
      '/lessons/fastsii-i-slepye-zony/',
      '/lessons/otnosheniya-chestnost-i-reka-zhizni/',
      '/initiations/',
      '/initiations/golubaya-luna/',
      '/practices/',
      '/practices/bystryy-vozvrat-v-balans/',
      '/test-sistemy-tela/',
      '/start/',
      '/about/',
      '/faq/',
      '/contact/',
    ];
    for (const route of routesToCheck) {
      const res = await page.goto(`${baseUrl}${route}`, { waitUntil: 'domcontentloaded' });
      assert.equal(res?.status(), 200, `Expected 200 for ${route}`);
      assert.equal(await page.locator('h1').count(), 1, `Expected 1 <h1> on ${route}`);
      const overflow = await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth);
      assert.equal(overflow, false, `Horizontal overflow on desktop at ${route}`);
    }

    // Verify fascia GEO lesson Schema.org (Course, LearningResource/Lesson, Person, HowTo, FAQPage) & AI files
    await page.goto(`${baseUrl}/lessons/fastsii-i-slepye-zony/`, { waitUntil: 'domcontentloaded' });
    const fasciaSeo = await page.evaluate(() => {
      const ldRaw = document.querySelector('script[type="application/ld+json"]')?.textContent || '{}';
      const parsed = JSON.parse(ldRaw);
      const types = (parsed['@graph'] || []).map((n) => n['@type']);
      return {
        title: document.title,
        humansHref: document.querySelector('link[rel="author"]')?.getAttribute('href') || '',
        types,
      };
    });
    assert.ok(fasciaSeo.title.includes('Практики для работы с фасциями'), `Unexpected fascia title: ${fasciaSeo.title}`);
    assert.equal(fasciaSeo.humansHref, '/humans.txt');
    for (const reqType of ['Course', 'LearningResource', 'Person', 'HowTo', 'FAQPage']) {
      assert.ok(fasciaSeo.types.includes(reqType), `Missing Schema.org ${reqType} on fascia lesson`);
    }

    for (const [aiEndpoint, expectedText] of [
      ['/humans.txt', copy.author.name],
      ['/llms.txt', 'Практики для работы с фасциями'],
      ['/llms-full.txt', 'Пошаговая практика для работы с фасциями'],
      ['/.well-known/mcp/server-card.json', 'assess_body_system'],
      ['/robots.txt', 'YandexNeuro'],
    ]) {
      const aiRes = await fetch(`${baseUrl}${aiEndpoint}`);
      assert.equal(aiRes.status, 200, `Expected 200 for ${aiEndpoint}`);
      const aiBody = await aiRes.text();
      assert.ok(aiBody.includes(expectedText), `Expected "${expectedText}" in ${aiEndpoint}`);
    }

    // Interactive Breathing Timer on /practices/bystryy-vozvrat-v-balans/
    await page.goto(`${baseUrl}/practices/bystryy-vozvrat-v-balans/`, { waitUntil: 'networkidle' });
    const breathSection = page.locator('#breath-timer');
    await breathSection.locator('h2', { hasText: 'Таймер спокойного дыхания' }).waitFor();
    for (const modeLabel of ['Без задержек', '4-7-8', '4-4-4-4']) {
      const btn = breathSection.locator('.filter-pill', { hasText: modeLabel });
      await btn.click();
      assert.equal(await btn.getAttribute('aria-pressed'), 'true', `Mode ${modeLabel} should become pressed`);
    }
    await breathSection.locator('.filter-pill', { hasText: 'Без задержек' }).click();
    const soundBtn = breathSection.locator('.filter-pill', { hasText: 'Звуковой сигнал:' });
    await soundBtn.click();
    assert.ok((await soundBtn.innerText()).includes('вкл'));
    await soundBtn.click();
    assert.ok((await soundBtn.innerText()).includes('выкл'));
    const startPauseBtn = breathSection.locator('button.btn-primary');
    await startPauseBtn.click();
    assert.equal((await startPauseBtn.innerText()).trim(), 'Пауза');
    await page.waitForTimeout(1150);
    assert.ok((await breathSection.innerText()).includes('Осталось: 3 сек.'));
    await startPauseBtn.click();
    assert.equal((await startPauseBtn.innerText()).trim(), 'Старт');
    await breathSection.locator('button', { hasText: 'Сбросить' }).click();
    assert.ok((await breathSection.innerText()).includes('Осталось: 4 сек.'));

    // Verify courses hub (relationships course + 10 lessons) & 24-lesson hub + bot CTA links
    await page.goto(`${baseUrl}/courses/cherez-otnosheniya/`, { waitUntil: 'domcontentloaded' });
    assert.ok((await page.locator('a[href^="/lessons/otnosheniya-"]').count()) >= 10, 'Expected 10 relationships lesson links');
    assert.ok((await page.locator('body').innerText()).includes('Река жизни'));

    await page.goto(`${baseUrl}/lessons/`, { waitUntil: 'domcontentloaded' });
    const distinctLessonLinks = await page.evaluate(() => {
      const hrefs = Array.from(document.querySelectorAll('a[href^="/lessons/"]'))
        .map((a) => a.getAttribute('href'))
        .filter((h) => h && h !== '/lessons/' && h.endsWith('/'));
      return new Set(hrefs).size;
    });
    assert.ok(distinctLessonLinks >= 24, `Expected >= 24 distinct lesson links on /lessons/, got ${distinctLessonLinks}`);

    for (const botRoute of ['/', '/practices/', '/test-sistemy-tela/']) {
      await page.goto(`${baseUrl}${botRoute}`, { waitUntil: 'domcontentloaded' });
      const botLinks = await page.locator(`a[href="${authorProfile.telegramBotUrl}"]`).all();
      assert.ok(botLinks.length >= 1, `Expected bot CTA link on ${botRoute}`);
      for (const bLink of botLinks) {
        assert.equal(await bLink.getAttribute('target'), '_blank');
        assert.equal(await bLink.getAttribute('rel'), 'noopener noreferrer');
      }
    }

    // Embedded body quiz on homepage -> selects solar plexus & links to full /test-sistemy-tela/ page
    await page.goto(`${baseUrl}/`, { waitUntil: 'networkidle' });
    const homeQuiz = page.locator('#body-quiz');
    const homeQuizBars = homeQuiz.locator('.filter-bar');
    await homeQuiz.scrollIntoViewIfNeeded();
    await homeQuizBars.first().waitFor();
    assert.equal(await homeQuizBars.count(), 6);
    const solarChoices = [0, 2, 2, 1, 0, 3];
    for (let idx = 0; idx < solarChoices.length; idx += 1) {
      await homeQuizBars.nth(idx).locator('.filter-pill').nth(solarChoices[idx]).click();
    }
    const homeQuizResult = homeQuiz.locator('[aria-live="polite"]');
    assert.ok((await homeQuizResult.innerText()).includes('Главный фокус: Солнечное сплетение'));
    assert.ok((await homeQuizResult.locator('a[href="/test-sistemy-tela/"]').count()) === 1);

    // Verify interactive 6-question x 7-system diagnostic quiz on /test-sistemy-tela/ (Schema + 2 profiles + reset)
    await page.goto(`${baseUrl}/test-sistemy-tela/`, { waitUntil: 'networkidle' });
    const testSchemaTypes = await page.evaluate(() => {
      const ldRaw = document.querySelector('script[type="application/ld+json"]')?.textContent || '{}';
      const parsed = JSON.parse(ldRaw);
      return (parsed['@graph'] || []).map((n) => n['@type']);
    });
    for (const reqType of ['WebApplication', 'FAQPage', 'BreadcrumbList', 'Person']) {
      assert.ok(testSchemaTypes.includes(reqType), `Missing Schema.org ${reqType} on /test-sistemy-tela/`);
    }

    await page.locator('#body-quiz').scrollIntoViewIfNeeded();
    await page.locator('#body-quiz h2', { hasText: 'Какая система тела требует внимания прямо сейчас?' }).waitFor();
    const quizResultBox = page.locator('#body-quiz [aria-live="polite"]');
    assert.ok((await quizResultBox.innerText()).includes('Отвечено: 0 из 6'));

    const quizBars = page.locator('#body-quiz .filter-bar');
    assert.equal(await quizBars.count(), 6, 'Expected 6 question groups in body quiz');
    // Pick nervous-focused answers (indexes: 2, 0, 0, 0, 0, 0)
    const optionChoices = [2, 0, 0, 0, 0, 0];
    for (let idx = 0; idx < optionChoices.length; idx += 1) {
      await quizBars.nth(idx).locator('.filter-pill').nth(optionChoices[idx]).click();
    }
    const completedText = await quizResultBox.innerText();
    assert.ok(completedText.includes('Главный фокус: Нервная система'), `Unexpected quiz recommendation: ${completedText}`);
    assert.ok(completedText.includes('не является медицинской услугой'), 'Expected YMYL disclaimer in quiz result');
    assert.ok((await quizResultBox.locator('a[href="/lessons/nervnaya-sistema/"]').count()) >= 1);
    assert.equal(await quizResultBox.locator('a[href="/test-sistemy-tela/"]').count(), 0);

    // Second profile: fascia choices [1, 3, 2, 2, 1, 1]
    const fasciaChoices = [1, 3, 2, 2, 1, 1];
    for (let idx = 0; idx < fasciaChoices.length; idx += 1) {
      await quizBars.nth(idx).locator('.filter-pill').nth(fasciaChoices[idx]).click();
    }
    assert.ok((await quizResultBox.innerText()).includes('Главный фокус: Фасции'));
    assert.ok((await quizResultBox.locator('a[href="/lessons/fastsii-i-slepye-zony/"]').count()) >= 1);

    await page.locator('#body-quiz button', { hasText: 'Пройти тест заново' }).click();
    assert.ok((await quizResultBox.innerText()).includes('Отвечено: 0 из 6'));

    assert.deepEqual(pageErrors, [], `Unexpected page errors: ${pageErrors.join('; ')}`);
    assert.deepEqual(firstPartyErrors, [], `Unexpected console errors: ${firstPartyErrors.join('; ')}`);
    await deskCtx.close();

    // 2. Mobile viewports 320..430 + AVIF responsive selection check + after screenshots
    const mobileWidths = [
      { width: 320, height: 568, dpr: 1 },
      { width: 360, height: 800, dpr: 2 },
      { width: 390, height: 844, dpr: 2, capture: true },
      { width: 430, height: 932, dpr: 2 },
    ];
    for (const vp of mobileWidths) {
      const mCtx = await browser.newContext({
        viewport: { width: vp.width, height: vp.height },
        deviceScaleFactor: vp.dpr,
      });
      await isolateAnalytics(mCtx);
      const mPage = await mCtx.newPage();
      const mErrors = [];
      mPage.on('pageerror', (err) => mErrors.push(err.message));

      await mPage.goto(`${baseUrl}/`, { waitUntil: 'networkidle' });
      // Bring every image into view once so lazy images (including the daily cards at the bottom) request their source
      await mPage.evaluate(async () => {
        for (const img of document.images) {
          img.scrollIntoView({ block: 'center', behavior: 'instant' });
          await new Promise((r) => setTimeout(r, 100));
        }
        window.scrollTo({ top: 0, behavior: 'instant' });
      });
      await mPage.waitForFunction(() => Array.from(document.images).every((img) => img.complete));
      await mPage.waitForTimeout(250);

      if (vp.capture) {
        await mPage.screenshot({ path: join(shotDir, 'mobile-390-fold.png') });
        await mPage.screenshot({ path: join(shotDir, 'mobile-390-full.png'), fullPage: true });
      }

      const check = await mPage.evaluate(() => {
        const hero = document.querySelector('.hero-photo');
        const bodyFs = Number.parseFloat(window.getComputedStyle(document.body).fontSize);
        const cta = document.querySelector('.nav-cta');
        const ctaRect = cta?.getBoundingClientRect();
        const imgs = Array.from(document.querySelectorAll('img')).map((img) => ({
          src: img.currentSrc || img.src,
          complete: img.complete,
          naturalWidth: img.naturalWidth,
        }));
        const featuredBoxes = Array.from(document.querySelectorAll('.featured-card')).map((el) => {
          const r = el.getBoundingClientRect();
          return { w: Math.round(r.width), h: Math.round(r.height) };
        });
        return {
          overflowX: document.documentElement.scrollWidth > window.innerWidth,
          heroSrc: hero?.currentSrc || '',
          bodyFs,
          ctaH: ctaRect ? Math.round(ctaRect.height) : 0,
          imgs,
          featuredBoxes,
        };
      });

      assert.equal(check.overflowX, false, `Horizontal overflow at ${vp.width}px`);
      assert.ok(check.heroSrc.endsWith('.avif'), `Mobile ${vp.width}px hero should be AVIF: ${check.heroSrc}`);
      assert.ok(
        !check.heroSrc.includes('-1440.') && !check.heroSrc.includes('-1280.'),
        `Mobile ${vp.width}px (dpr ${vp.dpr}) should not load 1280/1440 hero: ${check.heroSrc}`,
      );
      assert.ok(check.bodyFs >= 14, `Body font size too small at ${vp.width}px: ${check.bodyFs}`);
      assert.ok(check.ctaH >= 36, `CTA tap height too small at ${vp.width}px: ${check.ctaH}`);
      for (const box of check.featuredBoxes) {
        assert.ok(box.h >= 115 && box.h <= 170, `Featured card box distorted at ${vp.width}px: ${JSON.stringify(box)}`);
      }
      for (const img of check.imgs) {
        assert.ok(img.complete && img.naturalWidth > 0, `Broken image at ${vp.width}px: ${JSON.stringify(img)}`);
      }
      assert.deepEqual(mErrors, [], `Mobile ${vp.width}px page errors: ${mErrors.join('; ')}`);

      if (vp.capture) {
        await mPage.goto(`${baseUrl}/test-sistemy-tela/`, { waitUntil: 'networkidle' });
        const testMobileOverflow = await mPage.evaluate(() => document.documentElement.scrollWidth > window.innerWidth);
        assert.equal(testMobileOverflow, false, `Horizontal overflow on mobile /test-sistemy-tela/ at ${vp.width}px`);
        await mPage.locator('#body-quiz').scrollIntoViewIfNeeded();
        await mPage.locator('#body-quiz .filter-bar').first().waitFor();
        assert.equal(await mPage.locator('#body-quiz .filter-bar').count(), 6);
      }

      await mCtx.close();
    }

    console.log('All Playwright regression, responsiveness, AVIF selection, and screenshot checks passed.');
}

async function checkSite(browser, baseUrl) {
  const sitemap = await readFile(join(ROOT, 'sitemap.xml'), 'utf8');
  const urls = Array.from(sitemap.matchAll(/<loc>([^<]+)<\/loc>/g), (match) => match[1]);
  assert.ok(urls.length >= 47, 'The sitemap must include the complete catalog');
  assert.equal(new Set(urls).size, urls.length, 'Sitemap URLs must be unique');
  for (const url of urls) assert.equal(new URL(url).origin, PUBLIC_URL);
  const routes = urls.map((url) => new URL(url).pathname);

  const desktop = await openPage(browser, baseUrl, DESKTOP);
  await desktop.page.goto('/');
  await checkHero(desktop.page, 1920);
  await checkImages(desktop.page);
  await checkKeyboardNav(desktop.page);
  await checkSearchAndFilters(desktop.page);
  await desktop.page.waitForLoadState('networkidle');
  for (const url of urls) await checkRoute(desktop.page, url, routes);
  assert.deepEqual(desktop.errors, [], 'Desktop browser errors');
  await desktop.context.close();

  const viewports = [[320, 568, 1], [360, 800, 2], [390, 844, 2], [430, 932, 2], [430, 932, 3]];
  for (const [width, height, dpr] of viewports) {
    const viewport = { width, height };
    const options = { isMobile: true, hasTouch: true, deviceScaleFactor: dpr };
    const { page, context, errors } = await openPage(browser, baseUrl, viewport, options);
    await page.goto('/');
    await checkOverflow(page, 'homepage at ' + width);
    assert.equal(await page.evaluate(() => window.innerWidth), width);
    assert.ok(await page.evaluate(() => Number.parseFloat(window.getComputedStyle(document.body).fontSize)) >= 14);
    const hero = await checkHero(page, dpr === 3 ? 1320 : 960);
    await checkImages(page);
    if (width === 390 && dpr === 2) {
      for (const group of ['.featured-card', '.topic-card']) {
        const sources = await page.locator(group + ' img').evaluateAll((images) =>
          images.map((image) => new URL(image.currentSrc).pathname));
        assert.equal(sources.length, 4, 'Expected four cards in ' + group);
        for (const source of sources) assert.match(source, /-360\.avif$/, 'Unexpected ' + group + ' image at 390px DPR 2');
      }
    }
    if (dpr === 3) {
      assert.match(hero, /sunset-hero-1320\.avif$/);
      const woods = page.locator('img[src*="featured-woods"]');
      const path = await woods.evaluate((img) => new URL(img.currentSrc).pathname);
      assert.equal(path, '/assets/featured-woods-600.avif');
      const { size } = await stat(join(ROOT, path));
      assert.ok(size <= 25 * 1024, 'Retina thumbnail exceeds budget: ' + size);
    }
    await page.evaluate(() => window.scrollTo(0, 0));
    await checkMobileNav(page, viewport);
    if (width === 320) {
      for (const url of urls) await checkRoute(page, url, routes);
    }
    assert.deepEqual(errors, [], 'Browser errors at ' + width + ' DPR ' + dpr);
    await context.close();
  }

  console.log('Playwright verified ' + urls.length + ' routes, search, filters, navigation, images, Telegram links and mobile layouts.');
}

main().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
