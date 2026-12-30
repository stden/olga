import { catalogMeta, loadSiteContentFromDb } from '../mcp-server/db.mjs';
import { test, expect } from './browser-fixtures.js';

const site = await loadSiteContentFromDb();
const catalog = catalogMeta(site);
const { articles, extraCourseLessons: extraLessons } = site;
const guides = {
  articles: Object.fromEntries(articles.map(({ slug, title }) => [slug, { h1Title: title }])),
  lessons: { ...site.lessonGuides, ...Object.fromEntries(extraLessons.map(lesson => [lesson.slug, lesson])) },
  initiations: site.initiationGuides,
  practices: site.practiceGuides,
};
const sections = {
  articles: articles.map(({ slug }) => slug),
  lessons: [...Object.values(catalog.lessonSlugs), ...extraLessons.map(lesson => lesson.slug)],
  initiations: Object.values(catalog.initiationMeta).map(({ slug }) => slug),
  practices: Object.values(catalog.practiceSlugs),
};
const lessonTotal = Object.values(catalog.lessonSlugs).length;
const contactLesson = catalog.legacyLessonRedirects['lesson-contact'];
const telegramAccount = new URL(site.catalog.contact.telegramUrl);
const bot = new URL(site.authorProfile.telegramBotUrl);
const canonicalOrigin = process.env.PLAYWRIGHT_CANONICAL_ORIGIN ?? 'http://osancara.com';

const mainNav = (page) => page.getByRole('navigation', { name: 'Навигация по разделам' });
const visibleLessons = (page) => page.locator('#catalog-results article:visible');

async function checkTelegramLinks(page, required = false) {
  // The URL can change before the new document and its deferred scripts are ready.
  await page.waitForLoadState('domcontentloaded');
  const links = page.locator('main a[href^="https://t.me/"]');
  if (required) await expect(links.first()).toBeVisible();

  for (const link of await links.all()) {
    const url = new URL(await link.getAttribute('href'));
    expect([telegramAccount, bot].some(account => url.origin === account.origin && url.pathname.toLowerCase() === account.pathname.toLowerCase())).toBe(true);
    await expect(link).toHaveAttribute('target', '_blank');
    await expect(link).toHaveAttribute('rel', /\bnoopener\b/);
  }
}

for (const [section, slugs] of Object.entries(sections)) {
  test(`opens all detail pages in the ${section} catalog`, async ({ page }) => {
    const hubUrl = `/${section}/`;
    await page.goto(hubUrl);
    const links = page.locator(`main a.hub-card[href^="${hubUrl}"]`);
    const expectedPaths = slugs.map((slug) => `${hubUrl}${slug}/`);
    const paths = await links.evaluateAll((elements) => elements.map((link) => link.pathname));
    expect(paths.toSorted()).toEqual(expectedPaths.toSorted());

    for (const path of expectedPaths) {
      await test.step(path, async () => {
        const link = page.locator(`main a.hub-card[href="${path}"]`);
        const title = await link.getByRole('heading', { level: section === 'lessons' ? 3 : 2 }).innerText();
        const slug = path.split('/').filter(Boolean).at(-1);
        const illustration = {
          lessons: `/assets/lesson-${slug}-384.avif`,
          initiations: `/assets/initiation-${slug}-384.avif`,
        }[section];
        if (illustration) {
          const thumbnail = link.locator('img');
          await expect(thumbnail).toHaveAttribute('src', illustration);
          await expect(thumbnail).toHaveAttribute('loading', 'lazy');
          await expect(thumbnail).toHaveAttribute('alt', '');
          await thumbnail.scrollIntoViewIfNeeded();
          expect(await thumbnail.evaluate(async (img) => {
            await img.decode();
            return [img.naturalWidth, img.naturalHeight];
          })).toEqual(section === 'lessons' ? [384, 192] : [384, 256]);
        }
        await link.click();
        await expect(page).toHaveURL(path);
        await expect(page.getByRole('heading', { level: 1 })).toHaveText(guides[section][slug]?.h1Title || title);
        await expect(page.locator('article.detail-card')).toBeVisible();
        if (section === 'initiations') {
          const image = page.locator('article.detail-card img');
          await expect(image).toHaveAttribute('src', `/assets/initiation-${slug}-960.avif`);
          await expect(image).toHaveAttribute('alt', /[а-яё]+\s+[а-яё]+/i);
          expect(await image.evaluate(async (img) => {
            await img.decode();
            return [img.naturalWidth, img.naturalHeight];
          })).toEqual([960, 640]);
        }
        await expect(page.locator('head link[rel="canonical"]')).toHaveAttribute('href', new URL(path, canonicalOrigin).href);
        await checkTelegramLinks(page, section === 'initiations');
        const backLink = page.getByRole('navigation', { name: 'Хлебные крошки' }).locator(`a[href="${hubUrl}"]`);
        await backLink.click();
        await expect(page).toHaveURL(hubUrl);
      });
    }
  });
}

test('wide single-column lesson cards use the full-size covers', async ({ page }) => {
  await page.setViewportSize({ width: 600, height: 800 });
  await page.goto('/lessons/');
  for (const slug of sections.lessons) {
    const cover = page.locator(`main a.hub-card[href="/lessons/${slug}/"] img`);
    await cover.scrollIntoViewIfNeeded();
    expect(await cover.evaluate(async (img) => {
      await img.decode();
      return [new URL(img.currentSrc).pathname, img.naturalWidth, img.naturalHeight];
    })).toEqual([`/assets/lesson-${slug}-640.avif`, 640, 320]);
  }
});

test('article diagrams open at full size and have readable text on a phone', async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 800 });
  await page.goto('/articles/');
  await page.getByRole('link', { name: 'Посмотреть две схемы' }).click();
  const section = page.locator('#infographics');
  await expect(section.getByRole('heading')).toBeInViewport();
  const images = section.getByRole('img');
  await expect(images).toHaveCount(2);
  for (const image of await images.all()) {
    await image.scrollIntoViewIfNeeded();
    await image.evaluate((img) => img.decode());
    const link = image.locator('..');
    await expect(link).toHaveAttribute('href', await image.getAttribute('src'));
    await expect(link).toHaveAccessibleName(/Увеличить схему/);
  }
  for (const summary of await section.locator('summary').all()) await summary.click();
  await expect(section.getByRole('listitem')).toHaveCount(5);
  await expect(section.getByText(/Во сколько завтра поговорим/)).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);
});

test('guides a first visit from the homepage to the breathing timer and a course section', async ({ page }) => {
  await page.goto('/');
  const nav = mainNav(page);
  await expect(nav.locator('[aria-current="page"]')).toHaveText('Главная');
  await page.locator('.home-hero').getByRole('link', { name: 'С чего начать' }).click();
  await expect(page).toHaveURL('/start/');
  await expect(page.locator('.step-list li')).toHaveCount(4);
  await page.getByRole('link', { name: 'паузу с таймером дыхания' }).click();
  await expect(page.locator('#breath-timer h2')).toBeInViewport();
  await expect(nav.locator('[aria-current="location"]')).toHaveText('Практики');
  await nav.getByRole('link', { name: 'Уроки' }).click();
  await expect(nav.locator('[aria-current="page"]')).toHaveText('Уроки');
  await page.locator('.detail-header').getByRole('link', { name: '«Через отношения»' }).click();
  await expect(page).toHaveURL('/lessons/#relationships-lessons');
  await expect(page.locator('#relationships-lessons h2')).toBeInViewport();
});

test('opens the quiz directly from the homepage shortcuts', async ({ page }) => {
  await page.goto('/');
  await page.locator('.home-shortcuts').getByRole('link', { name: /Тест о теле/ }).click();
  await expect(page).toHaveURL('/#body-quiz');
  await expect(page.locator('#body-quiz .filter-bar')).toHaveCount(6);
  await expect(page.locator('#body-quiz .filter-bar').first()).toBeInViewport();
});

test('uses the keyboard to search and clears the empty state', async ({ page }) => {
  await page.goto('/');
  const search = page.getByRole('searchbox', { name: 'Найдите практику под ваш запрос' });
  const catalogSearch = page.getByRole('searchbox', { name: 'Поиск по урокам, практикам и инициациям' });
  const results = page.locator('#catalog-results');

  await search.fill('  МЕРИДИАНЫ  ');
  await search.press('Enter');
  await expect(catalogSearch).toHaveValue(/МЕРИДИАНЫ/);
  await expect(page.locator('#catalog-count')).toBeFocused();
  await expect(results.locator('#meridiany')).toBeVisible();
  await expect(results.locator('#telo-mudraya-sistema')).toBeHidden();

  await catalogSearch.fill('zzzz-no-match');
  await expect(visibleLessons(page)).toHaveCount(0);
  await expect(page.locator('#catalog-empty')).toBeVisible();
  await page.getByRole('button', { name: 'Очистить поиск' }).click();
  await expect(catalogSearch).toHaveValue('');
  await expect(catalogSearch).toBeFocused();
  await expect(visibleLessons(page)).toHaveCount(lessonTotal);
  await expect(page.locator('#catalog-empty')).toBeHidden();
});

test('selects each category and expands all visible descriptions', async ({ page }) => {
  await page.goto('/');
  const topics = page.getByRole('group', { name: 'Направления курса' });
  const allSections = page.getByRole('button', { name: 'Все разделы' });
  const count = page.locator('#catalog-count');
  const categories = ['intro', 'energy', 'systems', 'mind'];

  for (const category of categories) {
    const button = topics.locator(`button[data-filter="${category}"]`);
    const matching = page.locator(`#catalog-results [data-category="${category}"]`);
    await button.focus();
    await button.press('Enter');
    await expect(button).toHaveAttribute('aria-pressed', 'true');
    await expect(allSections).toHaveAttribute('aria-pressed', 'false');
    await expect(count).toBeFocused();
    const total = await matching.count();
    expect(total).toBeGreaterThan(0);
    await expect(visibleLessons(page)).toHaveCount(total);
    const label = (await button.innerText()).replace('↘', '').trim();
    await expect(count).toHaveText(`${label} · Показано ${total} из ${lessonTotal} разделов`);
    await expect(visibleLessons(page).first()).toHaveAttribute('data-category', category);
  }

  const openDescriptions = page.locator('#catalog-results details[open]');
  await page.getByRole('button', { name: 'Развернуть все описания' }).click();
  await expect(openDescriptions).toHaveCount(await visibleLessons(page).count());
  await page.getByRole('button', { name: 'Свернуть все описания' }).click();
  await expect(openDescriptions).toHaveCount(0);
  await allSections.click();
  await expect(topics.locator('button[aria-pressed="true"]')).toHaveCount(0);
  await expect(visibleLessons(page)).toHaveCount(lessonTotal);
  await expect(count).toHaveText(`Показано ${lessonTotal} из ${lessonTotal} разделов`);
});

test('reveals and scrolls to a lesson hidden by a filter when its shortcut is used', async ({ page }) => {
  await page.goto('/');
  await page.locator('button[data-filter="mind"]').click();
  const lesson = page.locator(`#${contactLesson}`);
  await expect(lesson).toBeHidden();

  await page.evaluate(id => { window.location.hash = id; }, contactLesson);
  await expect(page).toHaveURL(`/#${contactLesson}`);
  await expect(visibleLessons(page)).toHaveCount(lessonTotal);
  await expect(lesson.locator('details')).toHaveAttribute('open', '');
  await expect.poll(() => lesson.evaluate((element) => {
    const { top } = element.getBoundingClientRect();
    const headerBottom = document.querySelector('.site-header').getBoundingClientRect().bottom;
    return top >= headerBottom - 1 && top < window.innerHeight;
  })).toBe(true);
});

test('opens a lesson from a legacy home anchor', async ({ page }) => {
  await page.goto('/#lesson-contact');
  const lesson = page.locator(`#${contactLesson}`);
  await expect(lesson.locator('details')).toHaveAttribute('open', '');
  await expect(lesson).toBeInViewport();
});

test('keeps the navigation and Telegram links usable', async ({ page }) => {
  await page.goto('/');
  await page.keyboard.press('Tab');
  await expect(page.getByRole('link', { name: 'К основному содержанию' })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('main')).toBeFocused();
  await checkTelegramLinks(page, true);
  const nav = mainNav(page);
  await nav.getByRole('link', { name: 'Курсы', exact: true }).click();
  await expect(page).toHaveURL('/courses/');
  await page.locator('main a[href="/courses/cherez-telo/"]').click();
  await expect(page).toHaveURL('/courses/cherez-telo/');
  await checkTelegramLinks(page, true);
  await page.getByRole('banner').getByRole('link', { name: 'Связаться', exact: true }).click();
  await expect(page).toHaveURL('/contact/');
  await checkTelegramLinks(page, true);

  await page.getByRole('link', { name: 'Перейти к поиску практик' }).click();
  await expect(page).toHaveURL('/#practice-search');
  await expect(page.getByRole('search', { name: 'Поиск практик' })).toBeInViewport();
  await page.locator('.home-shortcuts a[href="#daily"]').click();
  await expect(page).toHaveURL('/#daily');
  await expect(page.locator('#daily > .container > .section-head').getByRole('heading', { level: 2 })).toBeInViewport();
});

test.describe('catalog thumbnails on mobile', () => {
  test.use({ viewport: { width: 412, height: 823 }, isMobile: true, deviceScaleFactor: 1.75 });

  test('selects compact AVIF topic cards when 320 px is too small', async ({ page }) => {
    await page.goto('/#catalog');
    for (const image of await page.locator('.topic-card img').all()) {
      await image.scrollIntoViewIfNeeded();
      await expect.poll(() => image.evaluate((img) => img.currentSrc)).toMatch(/-(320|336)\.avif$/);
    }
  });
});

for (const width of [320, 390, 430]) {
  test.describe(`mobile at ${width}px`, () => {
    test.use({ viewport: { width, height: 844 }, isMobile: true, hasTouch: true, deviceScaleFactor: 2 });

    test('fits the viewport, loads images and keeps the mobile menu tappable', async ({ page }) => {
      await page.goto('/');
      await expect(page.getByRole('heading', { level: 1 })).toBeInViewport();
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(width);

      const nav = mainNav(page);
      await expect(nav.getByRole('link')).toHaveText([
        'Главная', 'Курсы', 'Уроки', 'Статьи', 'Инициации', 'Практики', 'Об авторе',
      ]);
      for (const link of await nav.getByRole('link').all()) {
        await expect(link).toBeInViewport();
        const box = await link.boundingBox();
        expect(box.width).toBeGreaterThanOrEqual(24);
        expect(box.height).toBeGreaterThanOrEqual(24);
      }

      for (const image of await page.locator('main img').all()) {
        await image.scrollIntoViewIfNeeded();
        await expect(image).toHaveAttribute('alt', /.*/);
        await expect(image).toHaveAttribute('width', /^[1-9]\d*$/);
        await expect(image).toHaveAttribute('height', /^[1-9]\d*$/);
        await expect.poll(() => image.evaluate((img) => img.complete && img.naturalWidth > 0)).toBe(true);
      }
      await nav.getByRole('link', { name: 'Инициации', exact: true }).tap();
      await expect(page).toHaveURL('/initiations/');
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(width);
      await nav.getByRole('link', { name: 'Главная', exact: true }).tap();
      await expect(page).toHaveURL('/');
    });
  });
}

test.describe('mobile hero resource', () => {
  test.use({ viewport: { width: 430, height: 844 }, isMobile: true, hasTouch: true, deviceScaleFactor: 2 });

  test('loads an eager AVIF with a WebP fallback and selects a mobile candidate', async ({ page }) => {
    await page.goto('/');
    const picture = page.locator('picture').filter({ has: page.locator('img.hero-photo') });
    const hero = picture.locator('img');
    await expect(hero).not.toHaveAttribute('loading', 'lazy');
    await expect(hero).toHaveAttribute('fetchpriority', 'high');
    const avifSources = picture.locator('source[type="image/avif"]');
    expect(await avifSources.count()).toBeGreaterThan(0);
    await expect(hero).toHaveAttribute('src', /\.webp(?:\?|$)/);
    await expect.poll(() => hero.evaluate((image) => image.complete && image.naturalWidth > 0)).toBe(true);

    const actual = await hero.evaluate((image) => {
      const picture = image.closest('picture');
      const candidates = Array.from(picture.querySelectorAll('source, img'))
        .flatMap((element) => (element.getAttribute('srcset') ?? '').split(','))
        .map((candidate) => candidate.trim().split(/\s+/));
      const source = candidates.find(([url]) => new URL(url, document.baseURI).href === image.currentSrc);
      return { path: new URL(image.currentSrc).pathname, width: Number.parseInt(source?.[1], 10) };
    });
    expect(actual.path).toMatch(/\.avif$/);
    expect(actual.width).toBeLessThanOrEqual(960);
  });
});
