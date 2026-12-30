import assert from 'node:assert/strict';
import { readdirSync } from 'node:fs';
import { Session } from 'node:inspector/promises';
import { basename } from 'node:path';

const components = new URL('../scripts/build/components/', import.meta.url);

export async function startCoverage() {
  const session = new Session();
  session.connect();
  await session.post('Profiler.enable');
  await session.post('Profiler.startPreciseCoverage', { callCount: true, detailed: true });
  return session;
}

async function checkOptionalContent(html, site, pages) {
  const load = async name => (await import(new URL(name + '.svelte', components))).default;
  const [Guide, Lead, StaticPage, Course, Reviews, Material] = await Promise.all(
    ['GuideOffer', 'Lead', 'StaticPage', 'Course', 'Reviews', 'Material'].map(load),
  );
  const minimal = {
    ...site, guideUrl: 'https://t.me/author', zoomMeetings: null,
    authorProfile: { authorPhoto: '/portrait.webp', authorPhotoAlt: 'Автор' },
  };
  const guide = html(Guide, { site: minimal });
  assert.match(guide, /Запросить PDF у Ольги в Telegram/);
  assert.match(guide, /черновик сообщения/);
  assert.match(html(Lead, { site: minimal }), /href="https:\/\/t.me\/author"[^>]*>.*Запросить гайд/s);
  const bio = html(StaticPage, { site: minimal, page: { kind: 'about' } });
  assert.match(bio, /Об авторе/);
  assert.match(bio, /src="\/portrait.webp"/);
  assert.doesNotMatch(bio, /Границы применимости|Принципы методологии|Редакционная политика/);
  assert.doesNotMatch(html(StaticPage, { page: { kind: 'unknown' } }), /<article|<h1/);

  const edited = {
    ...minimal,
    copy: {
      ...site.copy,
      author: { ...site.copy.author, name: 'A & B' },
      components: { ...site.copy.components, personalExperience: 'Before <after>' },
    },
  };
  const editedBio = html(StaticPage, { site: edited, page: { kind: 'about' } });
  assert.match(editedBio, /<h1>A &amp; B<\/h1>/);
  assert.match(editedBio, /<h2>Before &lt;after>/);

  const course = pages.find(page => page.kind === 'course');
  const view = { ...course.view, lessons: [], initiations: [] };
  const empty = html(Course, { site: minimal, page: { view } });
  assert.doesNotMatch(empty, /Уроки программы|id="zoom-meetings"|undefined/);
  const slug = 'koridor-solntsestoyaniya';
  const intensive = html(Course, {
    site: { ...minimal, courseExtras: { [slug]: {} }, zoomMeetings: { title: 'Встреча' } },
    page: { view: { ...view, course: { ...view.course, slug } } },
  });
  assert.match(intensive, /Что входит в интенсив/);
  assert.match(intensive, /<h2>Встреча<\/h2>/);
  const items = [
    { courseSlug: course.view.course.slug, authorName: 'А', body: 'A < B', createdDate: '2026-01-01' },
    { courseSlug: course.view.course.slug, authorName: 'Б', body: 'Другой отзыв' },
  ];
  const reviews = html(Reviews, { items, showCourse: true });
  assert.match(reviews, /A &lt; B/);
  assert.match(reviews, /2026-01-01/);
  assert.ok(reviews.includes(site.courses[items[0].courseSlug].url));
  assert.doesNotMatch(html(Reviews, { items }), /href=|undefined/);

  const lesson = pages.find(page => page.kind === 'lesson');
  const showMedia = media => html(Material, {
    page: {
      ...lesson,
      blocks: ['theory', 'media', 'details', 'benefits', 'related'].map(block => ({ block })),
      view: {
        ...lesson.view, paragraphs: [], intro: 'Вместо абзацев', guide: { media },
        item: { ...lesson.view.item, details: null, relatedInitiations: [] },
      },
    },
  });
  const audio = showMedia({ kind: 'audio', src: '/sample.mp3' });
  assert.match(audio, /Вместо абзацев/);
  assert.match(audio, /data-media-kind="audio".*Аудиопрактика урока/);
  assert.doesNotMatch(audio, /data-media-poster|undefined/);
  const video = showMedia({ kind: 'video', src: '/sample.mp4', poster: '/cover.webp' });
  assert.match(video, /Видеопрактика урока/);
  assert.match(video, /data-media-poster="\/cover.webp"/);
  assert.match(showMedia({ kind: 'audio', src: '/sample.mp3', title: 'Запись' }), /<strong>Запись<\/strong>/);
}

export async function checkComponents(session, html, site, pages) {
  await checkOptionalContent(html, site, pages);
  const { result } = await session.post('Profiler.takePreciseCoverage');
  session.disconnect();
  const modules = result.filter(({ url }) => url.startsWith(components.href) && url.endsWith('.svelte'));
  const expected = readdirSync(components).filter(file => file.endsWith('.svelte')).sort();
  assert.ok(expected.length > 0);
  assert.deepEqual(modules.map(({ url }) => basename(url)).sort(), expected);
  const missed = [];
  for (const { url, functions } of modules) {
    for (const { functionName, ranges } of functions) {
      for (const { count, startOffset, endOffset } of ranges) {
        if (!count) missed.push(`${basename(url)} ${functionName} ${startOffset}..${endOffset}`);
      }
    }
  }
  assert.deepEqual(missed, [], 'Uncovered Svelte SSR code ranges');
}
