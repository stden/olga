import { readFileSync } from 'node:fs';
import pg from 'pg';
import { linkCatalog, tokenizeText } from './catalog-model.mjs';

const SITE_SQL = readFileSync(new URL('./site.sql', import.meta.url), 'utf8');
const ORIGIN = 'http://osancara.com';

export function databaseUrl(url, path) {
  return url || process.env.DATABASE_URL || readFileSync(path, 'utf8').trim();
}

const pools = new Map();

function getPool(connectionString) {
  let pool = pools.get(connectionString);
  if (!pool) {
    pool = new pg.Pool({
      connectionString,
      max: 4,
      idleTimeoutMillis: 60_000,
      connectionTimeoutMillis: 5000,
      allowExitOnIdle: true,
      application_name: 'olga-catalog',
    });
    pool.on('error', (err) => {
      console.error('Unexpected PostgreSQL pool error:', err);
    });
    pools.set(connectionString, pool);
  }
  return pool;
}

export async function closePools() {
  const active = [...pools.values()];
  pools.clear();
  await Promise.allSettled(active.map((pool) => pool.end()));
}

async function withClient(url, fn, path = '/etc/olga/catalog.url') {
  const pool = getPool(databaseUrl(url, path));
  const client = await pool.connect();
  try {
    return await fn(client);
  } finally {
    client.release();
  }
}

function hydrateInitiationRow(row, origin) {
  return {
    id: row.id,
    htmlId: row.html_id,
    slug: row.slug,
    courseSlug: row.course_slug,
    lessonSlug: row.lesson_slug,
    group: row.group_type,
    title: row.title,
    meta: row.meta,
    url: `${origin}/#${row.html_id}`,
    pageUrl: `${origin}/initiations/${row.slug}/`,
  };
}

function hydrateLessonRow(row, origin) {
  return {
    index: row.lesson_index,
    id: row.id,
    htmlId: row.html_id,
    slug: row.slug,
    courseSlug: row.course_slug,
    category: row.category,
    categoryLabel: row.category_label,
    badge: row.badge,
    tags: row.tags_json,
    title: row.title,
    summary: row.summary,
    detailsTitle: row.details_title,
    details: row.details_json,
    searchKeywords: row.search_text,
    url: `${origin}/#${row.html_id}`,
    pageUrl: `${origin}/lessons/${row.slug}/`,
  };
}

function catalogFromRows(data, publicUrl) {
  const origin = publicUrl.replace(/\/+$/, '');
  const meta = data.meta;
  const courseRows = data.courses.map(row => ({
    ...row, paymentNote: row.payment_note, telegramUrl: row.telegram_url,
  }));
  const initiations = {
    course: [],
    space: [],
    spaceIntro: meta.space_initiations_intro,
  };
  for (const row of data.initiations) {
    initiations[row.group_type].push(hydrateInitiationRow(row, origin));
  }

  const lessons = data.lessons.map((row) => hydrateLessonRow(row, origin));
  const dailyPractices = data.practices.map((row) => ({
    id: row.id,
    number: row.number,
    slug: row.slug,
    title: row.title,
    description: row.description,
    url: `${origin}/#daily`,
    pageUrl: `${origin}/practices/${row.slug}/`,
  }));

  return {
    site: {
      title: meta.title,
      description: meta.description,
      url: origin,
      sitemapUrl: `${origin}/sitemap.xml`,
      eyebrow: meta.eyebrow,
      heading: meta.heading,
      lead: meta.lead,
    },
    ...linkCatalog(courseRows, lessons, initiations, origin),
    dailyPractices,
    format: {
      items: data.format,
      url: `${origin}/#format`,
    },
    author: {
      name: meta.author_name,
      bio: data.bio,
      quote: meta.author_quote,
      quoteAuthor: meta.author_quote_author,
      url: `${origin}/#about`,
    },
    contact: {
      heading: meta.contact_heading,
      text: meta.contact_text,
      telegramUrl: meta.telegram_url,
      telegramHandle: meta.telegram_handle,
      ctaLabel: meta.cta_label,
      url: `${origin}/#contact`,
    },
  };
}

// Convert the database column names once, keeping the public object shapes stable.
const names = {
  theory_json: 'theoryParagraphs', long_tail_json: 'longTailQueries',
  related_practices_json: 'relatedPracticeSlugs', extra_initiations_json: 'extraInitiationSlugs',
  related_lessons_json: 'relatedLessonSlugs', related_initiations_json: 'relatedInitiationSlugs',
  howto_json: 'howTo',
};
const project = row => Object.fromEntries(Object.entries(row).map(([field, value]) => [
  names[field] ?? field.replace(/_json$/, '').replace(/_([a-z])/g, (_, c) => c.toUpperCase()), value,
]));
const guides = (rows, key) => Object.fromEntries(rows.map(row => {
  const { [key]: slug, ...rest } = row;
  return [slug, project(rest)];
}));

function siteFromRows(data, origin) {
  if (!data.meta || !data.profile) throw new Error('Public catalog is missing site_meta or author_profile');
  const catalog = catalogFromRows(data, origin);
  const { copy, profile, meta } = data;
  const fields = {
    ...copy.author,
    author: meta.author_name.replace(/[()]/g, ''),
    alternateName: meta.author_name,
    alternateGenitive: meta.author_name.replace(copy.author.firstName, copy.author.firstGenitive),
    telegramHandle: meta.telegram_handle,
    telegramUrl: meta.telegram_url,
    botUrl: profile.telegram_bot_url,
    botHandle: profile.telegram_bot_url ? '@' + new URL(profile.telegram_bot_url).pathname.slice(1) : '',
    bodyCourse: catalog.courses.find(c => c.slug === 'cherez-telo').title,
  };
  copy.author.name = fields.author;
  const articles = data.articles.map(({ image_height: imageHeight, sort_order: _sortOrder, ...article }) => ({
    ...article, imageHeight,
  }));
  const site = JSON.parse(JSON.stringify({ ...data.sections, copy, articles }), (_, value) =>
    typeof value === 'string'
      ? value.replace(/\{(\w+)\}/g, (token, key) => Object.hasOwn(fields, key) ? fields[key] : token)
      : value);
  site.quiz.botUrl = fields.botUrl;
  return {
    ...site, catalog, disclaimer: site.copy.meta.disclaimer,
    lessonGuides: guides(data.lesson_guides, 'lesson_slug'),
    initiationGuides: guides(data.initiation_guides, 'initiation_slug'),
    practiceGuides: guides(data.practice_guides, 'practice_slug'),
    extraCourseLessons: data.extra_lessons.map(project),
    courseExtras: data.extras,
    authorProfile: {
      authorPhoto: profile.photo_url, authorPhotoAlt: profile.photo_alt,
      extraSameAs: profile.extra_same_as_json, telegramBotUrl: profile.telegram_bot_url,
      ...profile.metadata_json,
    },
    reviews: data.reviews.map(project),
    faqItems: data.faq,
    legacyLessonRedirects: data.lesson_redirects,
    legacyInitiationRedirects: data.initiation_redirects,
  };
}

export async function loadSiteContentFromDb(url, origin = ORIGIN) {
  return withClient(url, async client => siteFromRows((await client.query(SITE_SQL)).rows[0], origin));
}

export function catalogMeta(site) {
  const { courses, lessons, initiations, dailyPractices } = site.catalog;
  return {
    courses,
    categoryLabels: Object.fromEntries(lessons.map(row => [row.category, row.categoryLabel])),
    lessonSlugs: Object.fromEntries(lessons.map(row => [row.htmlId, row.slug])),
    legacyLessonRedirects: site.legacyLessonRedirects,
    initiationMeta: Object.fromEntries([...initiations.course, ...initiations.space]
      .map(({ htmlId, slug, courseSlug, lessonSlug }) => [htmlId, { slug, courseSlug, lessonSlug }])),
    legacyInitiationRedirects: site.legacyInitiationRedirects,
    practiceSlugs: Object.fromEntries(dailyPractices.map(row => [row.number, row.slug])),
  };
}

export function relationships(site) {
  return {
    ...site.courseExtras['cherez-otnosheniya'],
    lessons: site.extraCourseLessons,
    solsticeHighlights: site.courseExtras['koridor-solntsestoyaniya'],
    zoomMeetings: site.courseExtras.zoom_meetings,
  };
}

export async function refreshCatalogDb(url, buildEntries) {
  return withClient(url, async client => {
    await client.query('BEGIN');
    try {
      await client.query("SELECT pg_advisory_xact_lock(hashtext(current_schema() || '.olga-catalog'))");
      const { rows } = await client.query("SELECT to_regclass('site_meta') AS existing");
      if (!rows[0].existing) {
        const sql = readFileSync(new URL('../data/catalog.sql', import.meta.url), 'utf8');
        await client.query(sql);
      }
      const site = siteFromRows((await client.query(SITE_SQL)).rows[0], ORIGIN);
      const { catalog } = site;
      const entries = buildEntries(catalog, { ...site, relationshipsCourse: relationships(site) }, site.copy.catalog);
      await client.query('DELETE FROM search_documents');
      await client.query(`
        INSERT INTO search_documents(doc_id, id, kind, title, subtitle, text, url, search_blob, title_blob, metadata)
        SELECT n, item->>'id', item->>'kind', item->>'title', item->>'subtitle', item->>'text',
               item->>'url', item->>'searchBlob', item->>'titleBlob', item->'metadata'
        FROM jsonb_array_elements($1::jsonb) WITH ORDINALITY AS e(item, n)`, [JSON.stringify(entries)]);
      const plan = await client.query("EXPLAIN SELECT id FROM lessons WHERE category = 'systems' ORDER BY lesson_index");
      const counts = {
        courses: catalog.courses.length, lessons: catalog.lessons.length,
        extraCourseLessons: site.extraCourseLessons.length,
        lessonGuides: Object.keys(site.lessonGuides).length,
        initiationGuides: Object.keys(site.initiationGuides).length,
        practiceGuides: Object.keys(site.practiceGuides).length,
        courseInitiations: catalog.initiations.course.length, spaceInitiations: catalog.initiations.space.length,
        dailyPractices: catalog.dailyPractices.length, faqItems: site.faqItems.length,
        lessonRedirects: Object.keys(site.legacyLessonRedirects).length,
        initiationRedirects: Object.keys(site.legacyInitiationRedirects).length,
        testimonials: site.reviews.length, searchDocuments: entries.length, articles: site.articles.length,
      };
      await client.query('COMMIT');
      return { counts, explainQueryPlan: { lessonsByCategory: plan.rows.map(row => row['QUERY PLAN']) } };
    } catch (error) {
      await client.query('ROLLBACK');
      throw error;
    }
  }, '/etc/olga/editor.url');
}

export async function queryDbSearch(url, query, limit) {
  if (limit <= 0) return [];
  query = query.toLowerCase().replaceAll('ё', 'е').trim();
  const tokens = tokenizeText(query);
  if (query && !tokens.length) return [];
  return withClient(url, async client => {
    const { rows } = await client.query(`
      WITH terms AS (SELECT plainto_tsquery('russian', $1) AS q)
      SELECT id, kind, title, subtitle, text, url, metadata
      FROM search_documents, terms
      WHERE $1 = '' OR document @@ q OR EXISTS (
        SELECT 1 FROM unnest($2::text[]) word WHERE strpos(search_blob, word) > 0
      )
      ORDER BY ts_rank(document, q) DESC, (strpos(title_blob, $1) > 0) DESC, doc_id LIMIT $3`, [query, tokens, limit]);
    return rows;
  });
}
