import { linkCatalog, tokenizeText } from './catalog-model.mjs';
import { loadSiteContentFromDb, refreshCatalogDb } from './db.mjs';

const NAMED_ENTITIES = {
  amp: '&',
  lt: '<',
  gt: '>',
  quot: '"',
  apos: "'",
  '#39': "'",
  nbsp: ' ',
  laquo: '«',
  raquo: '»',
  mdash: '—',
  ndash: '–',
  middot: '·',
  hellip: '…',
};

/**
 * Decode common HTML named and numeric character entities.
 */
export function decodeHtml(str) {
  if (!str) return '';
  return str.replace(/&([a-zA-Z]+|#\d+|#x[0-9a-fA-F]+);/g, (full, entity) => {
    if (entity in NAMED_ENTITIES) return NAMED_ENTITIES[entity];
    if (entity.startsWith('#x') || entity.startsWith('#X')) {
      const code = Number.parseInt(entity.slice(2), 16);
      return code <= 0x10ffff ? String.fromCodePoint(code) : full;
    }
    if (entity.startsWith('#')) {
      const code = Number.parseInt(entity.slice(1), 10);
      return code <= 0x10ffff ? String.fromCodePoint(code) : full;
    }
    return full;
  });
}

/**
 * Remove HTML tags, decode entities, and normalize whitespace.
 */
export function stripTags(str) {
  if (!str) return '';
  return decodeHtml(
    str
      .replace(/<br\s*\/?>/gi, ' ')
      .replace(/<[^>]+>/g, ' '),
  )
    .replace(/\s+/g, ' ')
    .trim();
}

export function parseFaqFromHtml(html) {
  const faqSectionMatch = html.match(/<section\s+id="faq"[^>]*>([\s\S]*?)<\/section>/i);
  if (!faqSectionMatch) {
    throw new Error('Could not find <section id="faq"> in index.html');
  }
  const items = [];
  const itemRegex =
    /<details\b[^>]*>[\s\S]*?<summary>([\s\S]*?)<\/summary>[\s\S]*?<div[^>]*class="[^"]*details-body[^"]*"[^>]*>([\s\S]*?)<\/div>[\s\S]*?<\/details>/gi;
  for (const m of faqSectionMatch[1].matchAll(itemRegex)) {
    const question = stripTags(m[1]);
    const answer = stripTags(m[2]);
    if (question && answer) {
      items.push({ question, answer });
    }
  }
  if (items.length === 0) {
    throw new Error('No FAQ items found inside <section id="faq">');
  }
  return items;
}

function matchFirst(text, regex, group = 1) {
  const m = text.match(regex);
  return m ? m[group] : '';
}

function parseInitiationList(panelHtml, group, publicUrl, meta) {
  const ulHtml = matchFirst(panelHtml, /<ul[^>]*class="[^"]*init-list[^"]*"[^>]*>([\s\S]*?)<\/ul>/i);
  const items = [];
  const liRegex = /<li\b([^>]*)>([\s\S]*?)<\/li>/gi;
  let idx = 0;
  for (const match of ulHtml.matchAll(liRegex)) {
    idx += 1;
    const attrs = match[1];
    const block = match[2];
    const htmlId = matchFirst(attrs, /\bid="([^"]+)"/i) || null;
    const info = htmlId ? meta.initiationMeta?.[htmlId] ?? null : null;
    const slug = info?.slug ?? htmlId ?? null;
    const title = stripTags(matchFirst(block, /<span[^>]*class="[^"]*init-title[^"]*"[^>]*>([\s\S]*?)<\/span>/i));
    const metaText = stripTags(matchFirst(block, /<span[^>]*class="[^"]*init-meta[^"]*"[^>]*>([\s\S]*?)<\/span>/i));
    items.push({
      id: `initiation:${group}:${idx}`,
      htmlId,
      slug,
      courseSlug: info?.courseSlug ?? null,
      lessonSlug: info?.lessonSlug ?? null,
      group,
      title,
      meta: metaText,
      url: htmlId ? `${publicUrl}/#${htmlId}` : `${publicUrl}/#initiations`,
      pageUrl: slug ? `${publicUrl}/initiations/${slug}/` : `${publicUrl}/#initiations`,
    });
  }
  return items;
}

/**
 * Parse the homepage HTML into a structured catalog object.
 */
export function parseCatalogHtml(html, publicUrl = 'http://osancara.com', meta) {
  const origin = publicUrl.replace(/\/+$/, '');

  const title = stripTags(matchFirst(html, /<title>([\s\S]*?)<\/title>/i));
  const description = decodeHtml(
    matchFirst(html, /<meta\s+name="description"\s+content="([^"]*)"/i),
  ).trim();
  const eyebrow = stripTags(matchFirst(html, /<p[^>]*class="[^"]*home-eyebrow[^"]*"[^>]*>([\s\S]*?)<\/p>/i));
  const heading = stripTags(matchFirst(html, /<h1[^>]*id="home-title"[^>]*>([\s\S]*?)<\/h1>/i));
  const lead = stripTags(matchFirst(html, /<p[^>]*class="[^"]*home-lead[^"]*"[^>]*>([\s\S]*?)<\/p>/i));

  const lessons = [];
  const lessonRegex = /<article\s+class="lesson-card"([^>]*)>([\s\S]*?)<\/article>/gi;
  let lessonIndex = 0;
  for (const match of html.matchAll(lessonRegex)) {
    const attrs = match[1];
    const body = match[2];
    const htmlId = matchFirst(attrs, /\bid="([^"]+)"/i) || null;
    const category = matchFirst(attrs, /\bdata-category="([^"]+)"/i) || 'unknown';
    const searchKeywords = decodeHtml(matchFirst(attrs, /\bdata-search="([^"]*)"/i)).trim();
    const badge = stripTags(matchFirst(body, /<span[^>]*class="[^"]*lesson-badge[^"]*"[^>]*>([\s\S]*?)<\/span>/i));
    const tags = Array.from(body.matchAll(/<span[^>]*class="[^"]*\btag\b[^"]*"[^>]*>([\s\S]*?)<\/span>/gi))
      .map((m) => stripTags(m[1]))
      .filter(Boolean);
    const lessonTitle = stripTags(matchFirst(body, /<h3>([\s\S]*?)<\/h3>/i));
    const summary = stripTags(matchFirst(body, /<p[^>]*class="[^"]*card-summary[^"]*"[^>]*>([\s\S]*?)<\/p>/i));
    const detailsTitle = stripTags(matchFirst(body, /<summary>([\s\S]*?)<\/summary>/i));
    const detailsUl = matchFirst(body, /<div[^>]*class="[^"]*details-body[^"]*"[^>]*>[\s\S]*?<ul>([\s\S]*?)<\/ul>/i);
    const details = Array.from(detailsUl.matchAll(/<li>([\s\S]*?)<\/li>/gi))
      .map((m) => stripTags(m[1]))
      .filter(Boolean);

    const slug = htmlId ? meta.lessonSlugs?.[htmlId] ?? htmlId : null;

    lessons.push({
      index: lessonIndex,
      id: `lesson:${lessonIndex}`,
      htmlId,
      slug,
      courseSlug: 'cherez-telo',
      category,
      categoryLabel: meta.categoryLabels?.[category] ?? category,
      badge,
      tags,
      title: lessonTitle,
      summary,
      detailsTitle,
      details,
      searchKeywords,
      url: htmlId ? `${origin}/#${htmlId}` : `${origin}/#catalog`,
      pageUrl: slug ? `${origin}/lessons/${slug}/` : `${origin}/#catalog`,
    });
    lessonIndex += 1;
  }

  const coursePanel = matchFirst(html, /<div[^>]*class="[^"]*panel-course[^"]*"[^>]*>([\s\S]*?)<\/div>\s*<div[^>]*class="[^"]*panel-space[^"]*"/i);
  const spacePanel = matchFirst(html, /<div[^>]*class="[^"]*panel-space[^"]*"[^>]*>([\s\S]*?)<\/div>\s*<\/div>\s*<\/div>\s*<\/section>/i);
  const spaceIntro = stripTags(matchFirst(spacePanel, /<p[^>]*class="[^"]*panel-intro[^"]*"[^>]*>([\s\S]*?)<\/p>/i));

  const initiations = {
    course: parseInitiationList(coursePanel, 'course', origin, meta),
    space: parseInitiationList(spacePanel, 'space', origin, meta),
    spaceIntro,
  };

  const dailyPractices = [];
  const dailyRegex = /<article\s+class="daily-card[^"]*"[^>]*>([\s\S]*?)<\/article>/gi;
  let dailyIdx = 0;
  for (const match of html.matchAll(dailyRegex)) {
    dailyIdx += 1;
    const block = match[1];
    const number = stripTags(matchFirst(block, /<span[^>]*class="[^"]*daily-num[^"]*"[^>]*>([\s\S]*?)<\/span>/i));
    const practiceTitle = stripTags(matchFirst(block, /<h3>([\s\S]*?)<\/h3>/i));
    const practiceDesc = stripTags(matchFirst(block, /<p(?![^>]*card-page-link)[^>]*>([\s\S]*?)<\/p>/i));
    const slug = meta.practiceSlugs?.[number] ?? `practice-${dailyIdx}`;
    dailyPractices.push({
      id: `daily:${dailyIdx}`,
      number,
      slug,
      title: practiceTitle,
      description: practiceDesc,
      url: `${origin}/#daily`,
      pageUrl: `${origin}/practices/${slug}/`,
    });
  }

  const formatSection = matchFirst(html, /<section\s+id="format"[^>]*>([\s\S]*?)<\/section>/i);
  const formatBulletsHtml = matchFirst(formatSection, /<ul[^>]*class="[^"]*bullet-list[^"]*"[^>]*>([\s\S]*?)<\/ul>/i);
  const formatItems = Array.from(formatBulletsHtml.matchAll(/<li>([\s\S]*?)<\/li>/gi))
    .map((m) => stripTags(m[1]))
    .filter(Boolean);

  const authorPanel = matchFirst(html, /<div\s+id="about"[^>]*class="[^"]*author-panel[^"]*"[^>]*>([\s\S]*?)<\/div>\s*<\/div>\s*<\/section>/i);
  const authorName = stripTags(matchFirst(authorPanel, /<h2>([\s\S]*?)<\/h2>/i));
  const authorBio = Array.from(authorPanel.matchAll(/<p(?![^>]*section-kicker)[^>]*>([\s\S]*?)<\/p>/gi))
    .map((m) => stripTags(m[1]))
    .filter(Boolean);
  const blockquoteRaw = matchFirst(authorPanel, /<blockquote[^>]*class="[^"]*author-quote[^"]*"[^>]*>([\s\S]*?)<\/blockquote>/i);
  const quoteAuthor = stripTags(matchFirst(blockquoteRaw, /<footer>([\s\S]*?)<\/footer>/i));
  const quote = stripTags(blockquoteRaw.replace(/<footer>[\s\S]*?<\/footer>/i, ''));

  const contactSection = matchFirst(html, /<section\s+id="contact"[^>]*>([\s\S]*?)<\/section>/i);
  const contactHeading = stripTags(matchFirst(contactSection, /<h2>([\s\S]*?)<\/h2>/i));
  const contactText = stripTags(matchFirst(contactSection, /<p[^>]*class="[^"]*contact-text[^"]*"[^>]*>([\s\S]*?)<\/p>/i));
  const telegramUrl = decodeHtml(
    matchFirst(contactSection, /<a[^>]*href="(https:\/\/t\.me\/[^"]+)"[^>]*>/i),
  ).trim();
  const ctaLabel = stripTags(matchFirst(contactSection, /<a[^>]*href="https:\/\/t\.me\/[^"]+"[^>]*>([\s\S]*?)<\/a>/i));
  const handleMatch = telegramUrl.match(/https:\/\/t\.me\/([^/?#]+)/i);
  const telegramHandle = handleMatch ? `@${handleMatch[1]}` : '';

  return {
    site: {
      title,
      description,
      url: origin,
      sitemapUrl: `${origin}/sitemap.xml`,
      eyebrow,
      heading,
      lead,
    },
    ...linkCatalog(meta.courses ?? [], lessons, initiations, origin),
    dailyPractices,
    format: {
      items: formatItems,
      url: `${origin}/#format`,
    },
    author: {
      name: authorName,
      bio: authorBio,
      quote,
      quoteAuthor,
      url: `${origin}/#about`,
    },
    contact: {
      heading: contactHeading,
      text: contactText,
      telegramUrl,
      telegramHandle,
      ctaLabel,
      url: `${origin}/#contact`,
    },
  };
}

const labelsByCatalog = new WeakMap();
let cachedEntry;

export function invalidateCatalogCache() {
  cachedEntry = undefined;
}

// Share one in-flight refresh across concurrent requests. Do not retain failures.
export async function loadCatalog(origin = 'http://osancara.com') {
  if (cachedEntry?.origin === origin && cachedEntry.expires > Date.now()) return cachedEntry.promise;
  const promise = loadSiteContentFromDb(undefined, origin).then(site => {
    labelsByCatalog.set(site.catalog, site.copy.catalog);
    return site.catalog;
  });
  cachedEntry = {
    origin,
    promise,
    expires: Date.now() + Number(process.env.CATALOG_CACHE_TTL_MS || 60_000),
  };
  try {
    return await promise;
  } catch (error) {
    invalidateCatalogCache();
    throw error;
  }
}

const INITIATION_SEARCH_GROUPS = [
  { group: 'course', label: 'courseInitiation', keywords: 'инициация курс' },
  { group: 'space', label: 'spaceInitiation', keywords: 'инициация настройка пространство' },
];

function guideSearchText(guide) {
  if (!guide) return '';
  return `${guide.h1Title ?? ''} ${(guide.whenUseful ?? []).join(' ')} ${guide.answerFirst ?? ''}`;
}

export function buildSearchableEntries(catalog, guides = {}, labels = labelsByCatalog.get(catalog)) {
  const { lessonGuides = {}, initiationGuides = {}, practiceGuides = {}, relationshipsCourse = null } = guides ?? {};
  const entries = [];

  for (const lesson of catalog.lessons) {
    const lGuide = lessonGuides[lesson.slug];
    const fullText = [
      `${lesson.badge}: ${lesson.title}`,
      `${labels.category}: ${lesson.categoryLabel}`,
      lesson.tags.length ? `${labels.formats}: ${lesson.tags.join(', ')}` : '',
      lGuide?.answerFirst || lesson.summary,
      lesson.details.length ? `${lesson.detailsTitle}:\n- ${lesson.details.join('\n- ')}` : '',
    ]
      .filter(Boolean)
      .join('\n\n');

    const extraSearch = lGuide
      ? `${lGuide.h1Title ?? ''} ${(lGuide.longTailQueries ?? []).join(' ')} ${lGuide.answerFirst ?? ''} ${(lGuide.theoryParagraphs ?? []).join(' ')}`
      : '';

    entries.push({
      id: lesson.id,
      kind: 'lesson',
      title: `${lesson.badge} — ${lesson.title}`,
      subtitle: lesson.categoryLabel,
      text: fullText,
      url: lesson.pageUrl,
      searchBlob: `${lesson.badge} ${lesson.title} ${lesson.categoryLabel} ${lesson.tags.join(' ')} ${lesson.summary} ${lesson.details.join(' ')} ${lesson.searchKeywords} ${extraSearch}`.toLowerCase(),
      titleBlob: `${lesson.badge} ${lesson.title} ${lGuide?.h1Title ?? ''}`.toLowerCase(),
      metadata: {
        kind: 'lesson',
        index: lesson.index,
        badge: lesson.badge,
        category: lesson.category,
        tags: lesson.tags,
      },
    });
  }

  for (const { group, label, keywords } of INITIATION_SEARCH_GROUPS) {
    for (const item of catalog.initiations[group]) {
      const guide = initiationGuides[item.slug];
      const text = `${item.title}\n${item.meta}`;
      entries.push({
        id: item.id,
        kind: 'initiation',
        title: `${labels[label]}: ${item.title}`,
        subtitle: item.meta,
        text: guide?.answerFirst ? `${text}\n\n${guide.answerFirst}` : text,
        url: item.pageUrl ?? item.url,
        searchBlob: `${keywords} ${item.title} ${item.meta} ${guideSearchText(guide)}`.toLowerCase(),
        titleBlob: `${item.title} ${guide?.h1Title ?? ''}`.toLowerCase(),
        metadata: { kind: 'initiation', group, meta: item.meta },
      });
    }
  }

  for (const practice of catalog.dailyPractices) {
    const pGuide = practiceGuides[practice.slug];
    entries.push({
      id: practice.id,
      kind: 'daily_practice',
      title: `${labels.daily} ${practice.number}: ${practice.title}`,
      subtitle: labels.dailySubtitle,
      text: pGuide?.answerFirst
        ? `${practice.number}. ${practice.title}\n\n${practice.description}\n\n${pGuide.answerFirst}`
        : `${practice.number}. ${practice.title}\n\n${practice.description}`,
      url: practice.pageUrl ?? practice.url,
      searchBlob: `ежедневная практика рекомендация ${practice.number} ${practice.title} ${practice.description} ${guideSearchText(pGuide)}`.toLowerCase(),
      titleBlob: `${practice.title} ${pGuide?.h1Title ?? ''}`.toLowerCase(),
      metadata: { kind: 'daily_practice', number: practice.number },
    });
  }

  entries.push({
    id: 'format',
    kind: 'format',
    title: labels.format,
    subtitle: labels.formatSubtitle,
    text: catalog.format.items.map((x) => `- ${x}`).join('\n'),
    url: catalog.format.url,
    searchBlob: `формат сопровождение чат эфир утренние вечерние энергообмен отношения ${catalog.format.items.join(' ')}`.toLowerCase(),
    titleBlob: 'формат курса и сопровождение',
    metadata: { kind: 'format' },
  });

  entries.push({
    id: 'author',
    kind: 'author',
    title: `${labels.author}: ${catalog.author.name}`,
    subtitle: labels.authorSubtitle,
    text: [...catalog.author.bio, `«${catalog.author.quote}» ${catalog.author.quoteAuthor}`].join('\n\n'),
    url: catalog.author.url,
    searchBlob: `автор ${catalog.author.name} кризис выгорание биография ${catalog.author.bio.join(' ')} ${catalog.author.quote}`.toLowerCase(),
    titleBlob: `автор ${catalog.author.name}`.toLowerCase(),
    metadata: { kind: 'author' },
  });

  entries.push({
    id: 'contact',
    kind: 'contact',
    title: catalog.contact.heading || labels.contact,
    subtitle: catalog.contact.telegramHandle,
    text: `${catalog.contact.text}\n\nTelegram: ${catalog.contact.telegramUrl} (${catalog.contact.telegramHandle})`,
    url: catalog.contact.url,
    searchBlob: `контакт доступ telegram телеграм присоединиться запись ${catalog.contact.heading} ${catalog.contact.text} ${catalog.contact.telegramHandle}`.toLowerCase(),
    titleBlob: 'контакты telegram доступ к курсу',
    metadata: { kind: 'contact', telegram: catalog.contact.telegramUrl },
  });

  if (relationshipsCourse) {
    const origin = catalog.site.url.replace(/\/+$/, '');
    for (const rl of relationshipsCourse.lessons ?? []) {
      entries.push({
        id: `rel-lesson:${rl.lessonNumber}`,
        kind: 'lesson',
        title: `${rl.badge} — ${rl.title}`,
        subtitle: labels.relationships,
        text: `${rl.h1Title}\n\n${rl.answerFirst}\n\n${(rl.details ?? []).join('\n- ')}`,
        url: `${origin}/lessons/${rl.slug}/`,
        searchBlob: `отношения курс ${rl.badge} ${rl.title} ${rl.h1Title} ${rl.answerFirst} ${(rl.longTailQueries ?? []).join(' ')} ${(rl.details ?? []).join(' ')} река жизни колесо чувств золотой шар славление рода`.toLowerCase(),
        titleBlob: `${rl.badge} ${rl.title} ${rl.h1Title}`.toLowerCase(),
        metadata: { kind: 'lesson', course: 'cherez-otnosheniya', lessonNumber: rl.lessonNumber },
      });
    }

    const solstice = catalog.courses.find((c) => c.slug === 'koridor-solntsestoyaniya');
    const sh = relationshipsCourse.solsticeHighlights;
    if (solstice && sh) {
      entries.push({
        id: 'course:koridor-solntsestoyaniya',
        kind: 'course',
        title: `${solstice.title} — ${solstice.subtitle}`,
        subtitle: labels.solstice,
        text: `${solstice.summary}\n\n${(sh.items ?? []).join('\n- ')}`,
        url: solstice.url,
        searchBlob: `коридор солнцестояния интенсив zoom утренние эфиры колесо баланса желания единое сердце ${solstice.summary} ${(sh.items ?? []).join(' ')}`.toLowerCase(),
        titleBlob: `${solstice.title} интенсив солнцестояния`.toLowerCase(),
        metadata: { kind: 'course', course: 'koridor-solntsestoyaniya' },
      });
    }

    const zm = relationshipsCourse.zoomMeetings;
    if (zm) {
      entries.push({
        id: 'zoom-meetings',
        kind: 'format',
        title: zm.title,
        subtitle: zm.schedule,
        text: `${zm.summary}\n\n${(zm.items ?? []).join('\n- ')}`,
        url: `${origin}/courses/#zoom-meetings`,
        searchBlob: `еженедельные живые встречи zoom четверг эфир инициация разбор страх самоценность ${zm.schedule} ${zm.summary} ${(zm.items ?? []).join(' ')}`.toLowerCase(),
        titleBlob: `живые встречи zoom расписание четверг`.toLowerCase(),
        metadata: { kind: 'format', topic: 'zoom-meetings' },
      });
    }
  }

  return entries;
}

const LESSON_CATEGORIES = ['intro', 'energy', 'systems', 'mind'];
const MAX_SEARCH_CACHE = 256;
const catalogIndexCache = new WeakMap();

function addPosting(rawMap, key, docIdx) {
  const list = rawMap.get(key);
  if (!list) {
    rawMap.set(key, [docIdx]);
    return;
  }
  if (list[list.length - 1] !== docIdx) {
    list.push(docIdx);
  }
}

function freezePostingMap(rawMap) {
  const frozen = new Map();
  for (const [key, arr] of rawMap) {
    frozen.set(key, Uint32Array.from(arr));
  }
  return frozen;
}

function gallopLowerBound(arr, start, target) {
  const len = arr.length;
  let pos = start;
  if (pos >= len || arr[pos] >= target) return pos;
  let step = 1;
  let prev = pos;
  pos += 1;
  while (pos < len && arr[pos] < target) {
    prev = pos;
    step <<= 1;
    pos += step;
  }
  let lo = prev + 1;
  let hi = pos < len ? pos + 1 : len;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (arr[mid] < target) {
      lo = mid + 1;
    } else {
      hi = mid;
    }
  }
  return lo;
}

function intersectSortedLists(lists) {
  const count = lists.length;
  if (count === 1) return lists[0];

  const ordered =
    count === 2
      ? lists[0].length <= lists[1].length
        ? [lists[0], lists[1]]
        : [lists[1], lists[0]]
      : [...lists].sort((a, b) => a.length - b.length);

  const smallest = ordered[0];
  const positions = new Uint32Array(count - 1);
  const result = [];
  for (let i = 0; i < smallest.length; i += 1) {
    const target = smallest[i];
    let matched = true;
    for (let k = 1; k < count; k += 1) {
      const list = ordered[k];
      const nextPos = gallopLowerBound(list, positions[k - 1], target);
      if (nextPos >= list.length) {
        return result;
      }
      positions[k - 1] = nextPos;
      if (list[nextPos] !== target) {
        matched = false;
        break;
      }
    }
    if (matched) {
      result.push(target);
    }
  }
  return result;
}

function projectLessonSummary(l) {
  return {
    id: l.id,
    index: l.index,
    slug: l.slug,
    courseSlug: l.courseSlug,
    badge: l.badge,
    category: l.category,
    categoryLabel: l.categoryLabel,
    tags: l.tags,
    title: l.title,
    summary: l.summary,
    url: l.url,
    pageUrl: l.pageUrl,
  };
}

function buildCatalogIndex(catalog, labels) {
  const entries = buildSearchableEntries(catalog, {}, labels);
  const entriesById = new Map();
  const rawCharIndex = new Map();
  const rawBigramIndex = new Map();
  const rawTrigramIndex = new Map();
  const entryTokenSets = new Array(entries.length);
  const entryTitleTokenSets = new Array(entries.length);

  for (let idx = 0; idx < entries.length; idx += 1) {
    const entry = entries[idx];
    entriesById.set(entry.id, {
      id: entry.id,
      title: entry.title,
      text: entry.text,
      url: entry.url,
      metadata: entry.metadata,
    });

    const tokenSet = new Set();
    for (const tok of tokenizeText(entry.searchBlob)) {
      tokenSet.add(tok);
      const len = tok.length;
      for (let i = 0; i < len; i += 1) {
        addPosting(rawCharIndex, tok[i], idx);
        if (i <= len - 2) {
          addPosting(rawBigramIndex, tok.slice(i, i + 2), idx);
        }
        if (i <= len - 3) {
          addPosting(rawTrigramIndex, tok.slice(i, i + 3), idx);
        }
      }
    }
    entryTokenSets[idx] = tokenSet;
    entryTitleTokenSets[idx] = new Set(tokenizeText(entry.titleBlob));
  }

  const charIndex = freezePostingMap(rawCharIndex);
  const bigramIndex = freezePostingMap(rawBigramIndex);
  const trigramIndex = freezePostingMap(rawTrigramIndex);

  const lessonsByIndex = new Map();
  const lessonsById = new Map();
  const lessonsBySlug = new Map();
  const lessonsByBadge = new Map();
  const lessonsByTitle = new Map();
  const lessonsByCategory = new Map([['all', []]]);
  for (const cat of LESSON_CATEGORIES) {
    lessonsByCategory.set(cat, []);
  }

  const lessonsNormalized = new Array(catalog.lessons.length);
  const rawLessonTrigramIndex = new Map();

  for (let lIdx = 0; lIdx < catalog.lessons.length; lIdx += 1) {
    const l = catalog.lessons[lIdx];
    const titleLower = (l.title ?? '').toLowerCase();
    const badgeLower = (l.badge ?? '').toLowerCase();
    lessonsNormalized[lIdx] = { lesson: l, titleLower, badgeLower };

    for (const tok of tokenizeText(`${titleLower} ${badgeLower}`)) {
      if (tok.length < 3) continue;
      for (let i = 0; i <= tok.length - 3; i += 1) {
        addPosting(rawLessonTrigramIndex, tok.slice(i, i + 3), lIdx);
      }
    }

    lessonsByIndex.set(l.index, l);
    if (l.id) lessonsById.set(l.id.toLowerCase(), l);
    if (l.slug) lessonsBySlug.set(l.slug.toLowerCase(), l);
    if (l.htmlId) lessonsBySlug.set(l.htmlId.toLowerCase(), l);
    if (badgeLower) lessonsByBadge.set(badgeLower, l);
    if (titleLower) lessonsByTitle.set(titleLower, l);

    const summary = projectLessonSummary(l);
    lessonsByCategory.get('all').push(summary);
    const catList = lessonsByCategory.get(l.category);
    if (catList) catList.push(summary);
  }

  const lessonTrigramIndex = freezePostingMap(rawLessonTrigramIndex);

  const guideMarkdown = renderGuideMarkdown(catalog, labels);
  const stats = {
    lessons: catalog.lessons.length,
    course_initiations: catalog.initiations.course.length,
    space_initiations: catalog.initiations.space.length,
    daily_practices: catalog.dailyPractices.length,
  };
  const overviewItem = {
    id: 'overview',
    title: catalog.site.title,
    text: guideMarkdown,
    url: catalog.site.url,
    metadata: { kind: 'overview', ...stats },
  };
  const catalogJson = JSON.stringify(catalog);

  return {
    entries,
    entriesById,
    entryTokenSets,
    entryTitleTokenSets,
    charIndex,
    bigramIndex,
    trigramIndex,
    visited: new Uint32Array(entries.length),
    visitStamp: 0,
    searchCache: new Map(),
    lessonsByIndex,
    lessonsById,
    lessonsBySlug,
    lessonsByBadge,
    lessonsByTitle,
    lessonsByCategory,
    lessonsNormalized,
    lessonTrigramIndex,
    guideMarkdown,
    stats,
    overviewItem,
    catalogJson,
  };
}

/**
 * Retrieve or build the non-enumerable WeakMap index for a catalog object (O(1) repeat access).
 */
export function getCatalogIndex(catalog, labels = labelsByCatalog.get(catalog)) {
  let idx = catalogIndexCache.get(catalog);
  if (!idx) {
    idx = buildCatalogIndex(catalog, labels);
    catalogIndexCache.set(catalog, idx);
  }
  return idx;
}

function isBetterScored(a, b) {
  if (a.score !== b.score) return a.score > b.score;
  if (a.matchedTokens !== b.matchedTokens) return a.matchedTokens > b.matchedTokens;
  return a.idx < b.idx;
}

function compareScoredDesc(a, b) {
  if (a.score !== b.score) return b.score - a.score;
  if (a.matchedTokens !== b.matchedTokens) return b.matchedTokens - a.matchedTokens;
  return a.idx - b.idx;
}

function selectTopK(scored, limit) {
  if (scored.length <= limit) {
    return scored.slice().sort(compareScoredDesc);
  }
  if (scored.length <= limit * 2) {
    return scored.slice().sort(compareScoredDesc).slice(0, limit);
  }
  // Min-heap of size `limit` keeping the weakest of top-K at index 0 -> O(k log limit)
  const heap = [];
  const siftUp = (idx) => {
    let i = idx;
    while (i > 0) {
      const p = (i - 1) >> 1;
      if (!isBetterScored(heap[p], heap[i])) break;
      const tmp = heap[p];
      heap[p] = heap[i];
      heap[i] = tmp;
      i = p;
    }
  };
  const siftDown = (idx) => {
    let i = idx;
    const len = heap.length;
    while (true) {
      const left = (i << 1) + 1;
      const right = left + 1;
      let weakest = i;
      if (left < len && isBetterScored(heap[weakest], heap[left])) weakest = left;
      if (right < len && isBetterScored(heap[weakest], heap[right])) weakest = right;
      if (weakest === i) break;
      const tmp = heap[i];
      heap[i] = heap[weakest];
      heap[weakest] = tmp;
      i = weakest;
    }
  };

  for (const item of scored) {
    if (heap.length < limit) {
      heap.push(item);
      siftUp(heap.length - 1);
    } else if (isBetterScored(item, heap[0])) {
      heap[0] = item;
      siftDown(0);
    }
  }
  return heap.sort(compareScoredDesc);
}

function collectTokenCandidates(index, token) {
  if (token.length === 1) {
    return index.charIndex.get(token) ?? [];
  }
  if (token.length === 2) {
    return index.bigramIndex.get(token) ?? [];
  }
  const lists = [];
  for (let i = 0; i <= token.length - 3; i += 1) {
    const s = index.trigramIndex.get(token.slice(i, i + 3));
    if (!s) {
      return [];
    }
    lists.push(s);
  }
  return intersectSortedLists(lists);
}

function collectCandidateIndices(index, tokens) {
  if (tokens.length === 1) {
    return collectTokenCandidates(index, tokens[0]);
  }
  if (index.visitStamp >= 0xffffffff) {
    index.visited.fill(0);
    index.visitStamp = 1;
  } else {
    index.visitStamp += 1;
  }
  const stamp = index.visitStamp;
  const visited = index.visited;
  const candidates = [];

  for (const token of tokens) {
    const list = collectTokenCandidates(index, token);
    for (let i = 0; i < list.length; i += 1) {
      const entryIdx = list[i];
      if (visited[entryIdx] !== stamp) {
        visited[entryIdx] = stamp;
        candidates.push(entryIdx);
      }
    }
  }
  return candidates;
}

/**
 * Search lessons, initiations, daily practices, format, author, and contact sections.
 */
export function searchCatalog(catalog, query, limit = 10) {
  if (limit <= 0) return [];
  const cleanQuery = (query ?? '').trim().toLowerCase();
  const idx = getCatalogIndex(catalog);
  const { entries } = idx;
  if (!cleanQuery) {
    return entries.slice(0, limit);
  }

  const cacheKey = `${limit}\0${cleanQuery}`;
  const cached = idx.searchCache.get(cacheKey);
  if (cached) {
    idx.searchCache.delete(cacheKey);
    idx.searchCache.set(cacheKey, cached);
    return cached.slice();
  }

  const tokens = tokenizeText(cleanQuery);
  if (tokens.length === 0) {
    return [];
  }

  const candidateIndices = collectCandidateIndices(idx, tokens);
  const scored = [];
  const singleIdenticalToken = tokens.length === 1 && cleanQuery === tokens[0];
  const { entryTokenSets, entryTitleTokenSets } = idx;

  for (let i = 0; i < candidateIndices.length; i += 1) {
    const entryIdx = candidateIndices[i];
    const entry = entries[entryIdx];
    const tokenSet = entryTokenSets[entryIdx];
    const titleTokenSet = entryTitleTokenSets[entryIdx];

    let matchedTokens = 0;
    let titleMatches = 0;
    let score = 0;

    for (let t = 0; t < tokens.length; t += 1) {
      const token = tokens[t];
      if (tokenSet.has(token) || entry.searchBlob.includes(token)) {
        matchedTokens += 1;
        score += 2;
        if (titleTokenSet.has(token) || entry.titleBlob.includes(token)) {
          titleMatches += 1;
          score += 3;
        }
      }
    }

    if (matchedTokens === 0) continue;

    if (matchedTokens === tokens.length) {
      score += 20;
      if (singleIdenticalToken) {
        score += 10;
        if (titleMatches === 1) {
          score += 8;
        }
      } else {
        if (entry.searchBlob.includes(cleanQuery)) {
          score += 10;
        }
        if (titleMatches === tokens.length && entry.titleBlob.includes(cleanQuery)) {
          score += 8;
        }
      }
    }

    scored.push({ idx: entryIdx, matchedTokens, score });
  }

  const winners = selectTopK(scored, limit);
  const result = winners.map((w) => ({
    ...entries[w.idx],
    matchedTokens: w.matchedTokens,
    score: w.score,
    order: w.idx,
  }));

  if (idx.searchCache.size >= MAX_SEARCH_CACHE) {
    idx.searchCache.delete(idx.searchCache.keys().next().value);
  }
  idx.searchCache.set(cacheKey, result);
  return result.slice();
}

/**
 * Resolve a lesson by partial substring via precomputed normalized lesson text and trigram index.
 */
export function findLessonBySubstring(catalog, lowerQuery) {
  if (!lowerQuery) return null;
  const idx = getCatalogIndex(catalog);
  const { lessonsNormalized, lessonTrigramIndex } = idx;

  if (lowerQuery.length >= 3) {
    const lists = [];
    for (const tok of tokenizeText(lowerQuery)) {
      if (tok.length < 3) continue;
      for (let i = 0; i <= tok.length - 3; i += 1) {
        const s = lessonTrigramIndex.get(tok.slice(i, i + 3));
        if (!s) {
          return null;
        }
        lists.push(s);
      }
    }
    if (lists.length > 0) {
      const candidates = intersectSortedLists(lists);
      for (let i = 0; i < candidates.length; i += 1) {
        const item = lessonsNormalized[candidates[i]];
        if (item.titleLower.includes(lowerQuery) || item.badgeLower.includes(lowerQuery)) {
          return item.lesson;
        }
      }
      return null;
    }
  }

  for (let i = 0; i < lessonsNormalized.length; i += 1) {
    const item = lessonsNormalized[i];
    if (item.titleLower.includes(lowerQuery) || item.badgeLower.includes(lowerQuery)) {
      return item.lesson;
    }
  }
  return null;
}

/**
 * Fetch a single catalog item by stable id (O(1) via prebuilt WeakMap index).
 */
export function fetchCatalogItem(catalog, id) {
  const key = (id ?? '').trim();
  if (!key) return null;

  const idx = getCatalogIndex(catalog);
  if (key === 'overview' || key === 'site') {
    return idx.overviewItem;
  }
  return idx.entriesById.get(key) ?? null;
}

/**
 * Return the memoized Markdown guide for olga://guide and overview consumption (O(1) on cache hit).
 */
export function buildGuideMarkdown(catalog) {
  return getCatalogIndex(catalog).guideMarkdown;
}

function renderGuideMarkdown(catalog, labels) {
  const lines = [
    `# ${catalog.site.heading} — ${catalog.site.title}`,
    '',
    `${catalog.site.eyebrow}. ${catalog.site.lead}`,
    '',
    `**${labels.site}:** ${catalog.site.url}`,
    `**${labels.description}:** ${catalog.site.description}`,
    '',
    `## ${labels.program} (${catalog.lessons.length} ${labels.sections})`,
  ];

  for (const lesson of catalog.lessons) {
    lines.push(
      '',
      `### ${lesson.badge}: ${lesson.title} (\`${lesson.id}\`)`,
      `*${labels.direction}:* ${lesson.categoryLabel} | *${labels.formats}:* ${lesson.tags.join(', ')}`,
      '',
      lesson.summary,
    );
    if (lesson.details.length) {
      lines.push('', `**${lesson.detailsTitle}:**`);
      for (const item of lesson.details) {
        lines.push(`- ${item}`);
      }
    }
  }

  lines.push('', `## ${labels.initiations}`);
  for (const item of catalog.initiations.course) {
    lines.push(`- **${item.title}** — ${item.meta} (\`${item.id}\`)`);
  }

  lines.push('', `## ${labels.space}`, '', catalog.initiations.spaceIntro);
  for (const item of catalog.initiations.space) {
    lines.push(`- **${item.title}** — ${item.meta} (\`${item.id}\`)`);
  }

  lines.push('', `## ${labels.practice}`);
  for (const practice of catalog.dailyPractices) {
    lines.push(`- **${practice.number}. ${practice.title}:** ${practice.description}`);
  }

  lines.push('', `## ${labels.format}`);
  for (const item of catalog.format.items) {
    lines.push(`- ${item}`);
  }

  lines.push('', `## ${labels.author} — ${catalog.author.name}`);
  for (const paragraph of catalog.author.bio) {
    lines.push('', paragraph);
  }
  if (catalog.author.quote) {
    lines.push('', `> ${catalog.author.quote} ${catalog.author.quoteAuthor}`);
  }

  lines.push(
    '',
    `## ${catalog.contact.heading}`,
    '',
    catalog.contact.text,
    '',
    `- **Telegram:** ${catalog.contact.telegramUrl} (${catalog.contact.telegramHandle})`,
  );

  return lines.join('\n');
}

export function refreshCatalog(url) {
  return refreshCatalogDb(url, buildSearchableEntries);
}

export async function loadSiteFromDb(url, origin) {
  const site = await loadSiteContentFromDb(url, origin);
  labelsByCatalog.set(site.catalog, site.copy.catalog);
  site.guideMd = renderGuideMarkdown(site.catalog, site.copy.catalog);
  return site;
}
