import { fileURLToPath } from 'node:url';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { EventEmitter } from 'node:events';
import { readFileSync } from 'node:fs';
import { createServer, request as httpRequest } from 'node:http';
import { after, before, describe, test } from 'node:test';
import {
  buildGuideMarkdown,
  buildSearchableEntries,
  decodeHtml,
  fetchCatalogItem,
  findLessonBySubstring,
  getCatalogIndex,
  invalidateCatalogCache,
  loadCatalog,
  parseCatalogHtml,
  refreshCatalog,
  searchCatalog,
  stripTags,
} from './catalog.mjs';
import {
  catalogMeta,
  loadSiteContentFromDb,
  queryDbSearch,
  refreshCatalogDb,
  relationships,
} from './db.mjs';
import { createTestSchema } from '../tests/fixtures/pg.mjs';
import { createMcpHttpHandler } from './server.mjs';

const HTML_PATH = fileURLToPath(new URL('../index.html', import.meta.url));
const PUBLIC_URL = 'http://osancara.com';
const site = await loadSiteContentFromDb();
const labels = site.copy.catalog;

describe('osancara.com catalog parser', () => {
  test('reuses the PostgreSQL catalog by default', async () => {
    invalidateCatalogCache();
    const [catalog, concurrent] = await Promise.all([loadCatalog(), loadCatalog()]);
    assert.equal(concurrent, catalog);
    assert.equal(await loadCatalog(), catalog);
    assert.deepEqual(catalog, site.catalog);
  });

  test('parses all lessons, initiations, daily practices, format, author, and contact cleanly', async () => {
    const catalog = await loadCatalog(PUBLIC_URL);

    assert.equal(catalog.site.url, PUBLIC_URL);
    assert.ok(catalog.site.title.includes('Путь к СЕБЕ'));
    assert.equal(catalog.courses.length, 3);
    assert.equal(catalog.lessons.length, 14);
    assert.ok(catalog.initiations.course.length >= 10);
    assert.ok(catalog.initiations.space.length >= 1);
    assert.equal(catalog.dailyPractices.length, 5);
    assert.ok(catalog.format.items.length >= 4);
    assert.ok(catalog.author.name.includes('Ольга'));
    assert.ok(catalog.author.quote.length > 10);
    assert.equal(catalog.contact.telegramUrl, 'https://t.me/OljCancara');
    assert.equal(catalog.contact.telegramHandle, '@OljCancara');

    const lessonUrls = catalog.lessons.map((l) => {
      assert.ok(l.htmlId, `lesson ${l.id} missing htmlId`);
      assert.ok(l.slug, `lesson ${l.id} missing slug`);
      assert.doesNotMatch(l.htmlId, /^(lesson-|urok-|vvodny-blok-)/);
      assert.equal(l.url, `${PUBLIC_URL}/#${l.slug}`);
      assert.match(l.pageUrl, /^http:\/\/osancara\.com\/lessons\/[a-z0-9-]+\/$/);
      assert.doesNotMatch(l.pageUrl, /\/(lesson-|urok-|vvodny-blok-)/);
      return l.pageUrl;
    });
    assert.equal(new Set(lessonUrls).size, 14);

    const courseInitUrls = catalog.initiations.course.map((item) => {
      assert.ok(item.htmlId, `course initiation ${item.id} missing htmlId`);
      assert.ok(item.slug, `course initiation ${item.id} missing slug`);
      assert.doesNotMatch(item.htmlId, /^initiation-\d+$/);
      assert.equal(item.url, `${PUBLIC_URL}/#${item.slug}`);
      assert.match(item.pageUrl, /^http:\/\/osancara\.com\/initiations\/[a-z0-9-]+\/$/);
      assert.doesNotMatch(item.pageUrl, /\/initiation-\d+\/$/);
      return item.pageUrl;
    });
    assert.equal(new Set(courseInitUrls).size, 12);

    const spaceInitUrls = catalog.initiations.space.map((item) => {
      assert.ok(item.htmlId, `space initiation ${item.id} missing htmlId`);
      assert.ok(item.slug, `space initiation ${item.id} missing slug`);
      assert.doesNotMatch(item.htmlId, /^space-\d+$/);
      assert.equal(item.url, `${PUBLIC_URL}/#${item.slug}`);
      assert.match(item.pageUrl, /^http:\/\/osancara\.com\/initiations\/[a-z0-9-]+\/$/);
      assert.doesNotMatch(item.pageUrl, /\/space-\d+\/$/);
      return item.pageUrl;
    });
    assert.equal(new Set(spaceInitUrls).size, 5);

    const practiceUrls = catalog.dailyPractices.map((item) => {
      assert.ok(item.slug, `practice ${item.id} missing slug`);
      assert.match(item.pageUrl, /^http:\/\/osancara\.com\/practices\/[a-z0-9-]+\/$/);
      return item.pageUrl;
    });
    assert.equal(new Set(practiceUrls).size, 5);

    const serialized = JSON.stringify(catalog);
    assert.equal(/<\/?(article|section|div|span|ul|li|strong|em|p|h[1-3]|blockquote|footer)\b/i.test(serialized), false);
  });

  test('the Markdown guide matches the overview for both catalog aliases', async () => {
    const catalog = await loadCatalog(PUBLIC_URL);
    const guide = buildGuideMarkdown(catalog);
    assert.ok(guide.startsWith(`# ${catalog.site.heading} — ${catalog.site.title}\n`));
    assert.ok(guide.includes(`## Программа курса (${catalog.lessons.length} разделов)`));
    assert.equal(fetchCatalogItem(catalog, 'overview').text, guide);
    assert.equal(fetchCatalogItem(catalog, 'site').text, guide);
  });

  test('O(1) WeakMap indexes and trigram search preserve exact parity and clean JSON serialization', async () => {
    const catalog = await loadCatalog(PUBLIC_URL);
    const beforeKeys = Object.keys(catalog);
    const beforeJson = JSON.stringify(catalog);

    const idx = getCatalogIndex(catalog);
    assert.ok(idx.trigramIndex.size > 100);
    assert.equal(getCatalogIndex(catalog), idx);
    assert.deepEqual(Object.keys(catalog), beforeKeys);
    assert.equal(JSON.stringify(catalog), beforeJson);

    assert.equal(fetchCatalogItem(catalog, 'lesson:6')?.id, 'lesson:6');
    assert.equal(fetchCatalogItem(catalog, 'overview')?.id, 'overview');
    assert.equal(fetchCatalogItem(catalog, 'nonexistent'), null);

    // Substring match, multi-word trigram match, 2-char token fallback, empty, and no-match
    assert.ok(searchCatalog(catalog, 'фасц', 5).some((r) => r.id === 'lesson:6'));
    const multi = searchCatalog(catalog, 'фасции слепые зоны', 10);
    assert.equal(multi[0]?.id, 'lesson:6');
    assert.ok(searchCatalog(catalog, 'дн', 5).some((r) => r.id === 'lesson:12'));
    assert.equal(searchCatalog(catalog, 'абвгд_несуществует', 5).length, 0);
    assert.equal(searchCatalog(catalog, '', 5).length, 5);
  });

  test('Uint32Array char/bigram/trigram search matches brute-force parity, isolates LRU cache, and supports explicit invalidation', async () => {
    const catalog = await loadCatalog(PUBLIC_URL);
    const idx = getCatalogIndex(catalog);
    assert.ok(idx.trigramIndex.size > 100);
    assert.ok(idx.bigramIndex.size > 50);
    assert.ok(idx.charIndex.size > 20);
    assert.ok(idx.lessonTrigramIndex.size > 20);

    function bruteForceSearch(query, limit = 10) {
      const cleanQuery = (query ?? '').trim().toLowerCase();
      const tokens = cleanQuery.split(/[\s,.;:!?/\\()«»"']+/).filter(Boolean);
      const scored = [];
      let order = 0;
      for (const entry of idx.entries) {
        let matchedTokens = 0;
        let score = 0;
        if (entry.searchBlob.includes(cleanQuery)) score += 10;
        if (entry.titleBlob.includes(cleanQuery)) score += 8;
        for (const token of tokens) {
          if (entry.searchBlob.includes(token)) {
            matchedTokens += 1;
            score += 2;
            if (entry.titleBlob.includes(token)) score += 3;
          }
        }
        if (matchedTokens === 0) continue;
        if (matchedTokens === tokens.length) score += 20;
        scored.push({ id: entry.id, score, matchedTokens, order });
        order += 1;
      }
      scored.sort((a, b) => b.score - a.score || b.matchedTokens - a.matchedTokens || a.order - b.order);
      return scored.slice(0, limit);
    }

    for (const query of ['к', 'дн', 'фасции дн', 'путь к себе', 'фасции слепые зоны', 'фасц']) {
      const expected = bruteForceSearch(query, 10);
      const actual = searchCatalog(catalog, query, 10);
      assert.deepEqual(
        actual.map((r) => ({ id: r.id, score: r.score, matchedTokens: r.matchedTokens })),
        expected.map((r) => ({ id: r.id, score: r.score, matchedTokens: r.matchedTokens })),
        `parity mismatch for query "${query}"`,
      );
    }

    // LRU cache isolation: mutating returned array must not corrupt subsequent cached hits
    const first = searchCatalog(catalog, 'фасции дн', 5);
    assert.ok(first.length >= 2);
    const expectedIds = first.map((r) => r.id);
    first.pop();
    const second = searchCatalog(catalog, 'фасции дн', 5);
    assert.deepEqual(
      second.map((r) => r.id),
      expectedIds,
    );

    // Cache reuse and explicit invalidation
    const sameRef = await loadCatalog(PUBLIC_URL);
    assert.equal(sameRef, catalog);
    invalidateCatalogCache();
    const reloaded = await loadCatalog(PUBLIC_URL);
    assert.notEqual(reloaded, catalog);
    assert.equal(reloaded.lessons.length, catalog.lessons.length);
  });

  test('covers entity decoding, gallop/min-heap topK, LRU eviction, and substring edge cases', async () => {
    assert.equal(decodeHtml(''), '');
    assert.equal(stripTags(''), '');
    assert.equal(
      stripTags('<p><b>Привет</b>&nbsp;&laquo;мир&raquo;<br/>&#8212; &#x2014; &mdash; &unknown; &amp;</p>'),
      'Привет «мир» — — — &unknown; &',
    );

    // Synthetic scaled catalog (80 lessons) to exercise gallopLowerBound, selectTopK min-heap, and searchCache eviction
    const base = await loadCatalog(PUBLIC_URL);
    const scaledLessons = [];
    for (let i = 0; i < 80; i += 1) {
      const tpl = base.lessons[i % base.lessons.length];
      const rareMarker = i === 0 || i === 35 || i === 79 ? ' редкимаркер' : '';
      scaledLessons.push({
        ...tpl,
        index: i,
        id: `lesson:${i}`,
        htmlId: `lesson-synth-${i}`,
        slug: `synth-${i}`,
        title: `${tpl.title}${rareMarker}`,
        searchKeywords: `${tpl.searchKeywords} общмаркер${rareMarker}`,
        relatedInitiations: [],
      });
    }
    const scaledCatalog = { ...base, lessons: scaledLessons };
    getCatalogIndex(scaledCatalog, labels);

    // Multi-token + trigram intersection where common term hits 80 docs and rare term hits [0, 35, 79] -> galloping
    const gallopHits = searchCatalog(scaledCatalog, 'общмаркер редкимаркер', 3);
    assert.equal(gallopHits.length, 3);
    assert.equal(gallopHits[0].matchedTokens, 2);

    // Exercise selectTopK min-heap siftUp/siftDown when scored.length (80) > limit * 2 (6)
    const topSmall = searchCatalog(scaledCatalog, 'общмаркер', 3);
    assert.equal(topSmall.length, 3);

    // Edge cases for searchCatalog & fetchCatalogItem
    assert.deepEqual(searchCatalog(base, 'фасции', 0), []);
    assert.deepEqual(searchCatalog(base, '!!!', 5), []);
    assert.ok(searchCatalog(base, '(фасции)', 5).length >= 1);
    assert.equal(fetchCatalogItem(base, ''), null);
    assert.equal(fetchCatalogItem(base, 'site')?.id, 'overview');

    // LRU searchCache eviction (> 256 unique keys) + visitStamp wraparound + title phrase boost
    const scaledIdx = getCatalogIndex(scaledCatalog);
    for (let i = 0; i < 260; i += 1) {
      searchCatalog(scaledCatalog, `общ_${i}`, 2);
    }
    assert.equal(scaledIdx.searchCache.size, 256);

    scaledIdx.visitStamp = 0xffffffff;
    assert.ok(searchCatalog(scaledCatalog, 'контакт собой', 5).length >= 1);
    assert.equal(scaledIdx.visitStamp, 1);

    const exactTitlePhrase = searchCatalog(base, 'контакт с собой', 5);
    assert.equal(exactTitlePhrase[0]?.id, 'lesson:1');

    // Include relationships course, solstice, and Zoom meetings in buildSearchableEntries
    const relCourse = relationships(site);
    const fullEntries = buildSearchableEntries(base, { relationshipsCourse: relCourse });
    assert.ok(fullEntries.some((e) => e.id === 'rel-lesson:1'));
    assert.ok(fullEntries.some((e) => e.id === 'course:koridor-solntsestoyaniya'));
    assert.ok(fullEntries.some((e) => e.id === 'zoom-meetings'));

    // findLessonBySubstring edge cases (including intersected non-adjacent trigrams)
    assert.equal(findLessonBySubstring(base, ''), null);
    assert.equal(findLessonBySubstring(base, 'несуществующий_урок'), null);
    assert.equal(findLessonBySubstring(base, 'урок система'), null);
    assert.equal(findLessonBySubstring(base, 'к д'), null);
    assert.equal(findLessonBySubstring(base, 'ъъ'), null);
    assert.equal(findLessonBySubstring(base, 'фасции')?.id, 'lesson:6');
  });
});

describe('osancara.com Streamable HTTP MCP server', () => {
  let server;
  let baseUrl;

  before(async () => {
    const handler = createMcpHttpHandler({ publicUrl: PUBLIC_URL });
    server = createServer(handler);
    await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
    const addr = server.address();
    baseUrl = `http://127.0.0.1:${addr.port}`;
  });

  after(async () => {
    await new Promise((resolve) => server.close(resolve));
  });

  function postRpc(payload) {
    return fetch(`${baseUrl}/mcp`, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        Accept: 'application/json, text/event-stream',
      },
      body: JSON.stringify(payload),
    });
  }

  async function rpc(method, params, id = 1) {
    const res = await postRpc({ jsonrpc: '2.0', id, method, params });
    const data = await res.json();
    return { status: res.status, headers: res.headers, data };
  }

  test('health, OPTIONS, GET 405, and DELETE 204 endpoints', async () => {
    for (const path of ['/health', '/mcp/health']) {
      const res = await fetch(`${baseUrl}${path}`);
      assert.equal(res.status, 200);
      const body = await res.json();
      assert.equal(body.status, 'ok');
      assert.equal(body.service, 'olga-mcp');
      assert.equal(body.mcp_endpoint, 'https://olga.hara.center/mcp');
      assert.equal(body.stats.lessons, 14);
      assert.equal(body.stats.daily_practices, 5);
    }

    const optRes = await fetch(`${baseUrl}/mcp`, { method: 'OPTIONS' });
    assert.equal(optRes.status, 204);
    assert.equal(optRes.headers.get('access-control-allow-origin'), '*');

    const getRes = await fetch(`${baseUrl}/mcp`);
    assert.equal(getRes.status, 405);
    assert.ok(getRes.headers.get('allow')?.includes('POST'));

    const delRes = await fetch(`${baseUrl}/mcp`, { method: 'DELETE' });
    assert.equal(delRes.status, 204);
  });

  test('initialize, notification 202, and ping', async () => {
    const init = await rpc('initialize', {
      protocolVersion: '2025-06-18',
      capabilities: {},
      clientInfo: { name: 'test-suite', version: '1.0.0' },
    });
    assert.equal(init.status, 200);
    assert.equal(init.data.result.protocolVersion, '2025-06-18');
    assert.equal(init.data.result.serverInfo.name, 'olga-hara-center');
    assert.ok(init.data.result.capabilities.tools);
    assert.ok(init.data.result.capabilities.resources);
    assert.ok(init.data.result.capabilities.prompts);

    const notifRes = await postRpc({ jsonrpc: '2.0', method: 'notifications/initialized' });
    assert.equal(notifRes.status, 202);

    const ping = await rpc('ping', {});
    assert.equal(ping.status, 200);
    assert.deepEqual(ping.data.result, {});
  });

  test('tools/list exposes 11 read-only tools and all 11 tools execute properly', async () => {
    const list = await rpc('tools/list', {});
    assert.equal(list.status, 200);
    assert.equal(list.data.result.tools.length, 11);
    for (const tool of list.data.result.tools) {
      assert.equal(tool.annotations?.readOnlyHint, true);
      assert.equal(tool.annotations?.destructiveHint, false);
    }

    const overview = await rpc('tools/call', { name: 'get_course_overview', arguments: {} });
    const overviewJson = JSON.parse(overview.data.result.content[0].text);
    assert.equal(overviewJson.stats.lessons, 14);
    assert.equal(overviewJson.stats.courses, 3);

    const courses = await rpc('tools/call', { name: 'list_courses', arguments: {} });
    const coursesJson = JSON.parse(courses.data.result.content[0].text);
    assert.equal(coursesJson.total, 3);

    const solarAssess = await rpc('tools/call', {
      name: 'assess_body_system',
      arguments: { symptoms: 'тяжесть и блок в солнечном сплетении и диафрагме' },
    });
    const solarAssessJson = JSON.parse(solarAssess.data.result.content[0].text);
    assert.equal(solarAssessJson.primary_system.key, 'solar');
    assert.equal(
      solarAssessJson.primary_system.recommended_lesson_url,
      `${PUBLIC_URL}/lessons/energeticheskie-tsentry/`,
    );
    assert.equal(solarAssessJson.interactive_test_url, `${PUBLIC_URL}/test-sistemy-tela/`);
    assert.ok(solarAssessJson.disclaimer.includes('не является медицинской'));

    const fasciaAssess = await rpc('tools/call', {
      name: 'assess_body_system',
      arguments: { answers: { q1: 1, q3: 2, q4: 'fascia' } },
    });
    const fasciaAssessJson = JSON.parse(fasciaAssess.data.result.content[0].text);
    assert.equal(fasciaAssessJson.primary_system.key, 'fascia');
    assert.equal(
      fasciaAssessJson.primary_system.recommended_lesson_url,
      `${PUBLIC_URL}/lessons/fastsii-i-slepye-zony/`,
    );

    const emptyAssess = await rpc('tools/call', { name: 'assess_body_system', arguments: {} });
    assert.equal(JSON.parse(emptyAssess.data.result.content[0].text).default_fallback_applied, true);

    const arrAssess = await rpc('tools/call', {
      name: 'assess_body_system',
      arguments: { symptoms: ['фасции', 'плечи'], answers: { other: 0 } },
    });
    assert.ok(JSON.parse(arrAssess.data.result.content[0].text).primary_system.score > 0);
    assert.equal(coursesJson.courses[0].url, `${PUBLIC_URL}/courses/cherez-telo/`);

    const lessons = await rpc('tools/call', { name: 'list_lessons', arguments: { category: 'systems' } });
    const lessonsJson = JSON.parse(lessons.data.result.content[0].text);
    assert.ok(lessonsJson.total >= 5);
    assert.ok(lessonsJson.lessons.every((l) => l.category === 'systems'));

    const lesson6 = await rpc('tools/call', { name: 'get_lesson', arguments: { lesson: 6 } });
    const lesson6Json = JSON.parse(lesson6.data.result.content[0].text);
    assert.equal(lesson6Json.id, 'lesson:6');
    assert.ok(lesson6Json.title.includes('Фасции'));

    for (const lookup of ['lesson:6', 'fastsii-i-slepye-zony', 'Урок 6', 'фасции']) {
      const res = await rpc('tools/call', { name: 'get_lesson', arguments: { lesson: lookup } });
      assert.equal(JSON.parse(res.data.result.content[0].text).id, 'lesson:6');
    }

    const inits = await rpc('tools/call', { name: 'list_initiations', arguments: { group: 'all' } });
    const initsJson = JSON.parse(inits.data.result.content[0].text);
    assert.ok(initsJson.course.length >= 10);
    assert.ok(initsJson.space.length >= 1);

    const daily = await rpc('tools/call', { name: 'list_daily_practices', arguments: {} });
    const dailyJson = JSON.parse(daily.data.result.content[0].text);
    assert.equal(dailyJson.total, 5);

    const searchMat = await rpc('tools/call', {
      name: 'search_materials',
      arguments: { query: 'фасции', limit: 5 },
    });
    const searchMatJson = JSON.parse(searchMat.data.result.content[0].text);
    assert.ok(searchMatJson.results.some((r) => r.id === 'lesson:6'));

    const authorContact = await rpc('tools/call', { name: 'get_author_and_contact', arguments: {} });
    const acJson = JSON.parse(authorContact.data.result.content[0].text);
    assert.equal(acJson.contact.telegramHandle, '@OljCancara');

    // ChatGPT Connectors search -> fetch roundtrip
    const connSearch = await rpc('tools/call', { name: 'search', arguments: { query: 'фасции' } });
    const connSearchJson = JSON.parse(connSearch.data.result.content[0].text);
    assert.ok(connSearchJson.results.length >= 1);
    const firstId = connSearchJson.results[0].id;
    assert.ok(connSearchJson.results[0].url.startsWith(PUBLIC_URL));

    const connFetch = await rpc('tools/call', { name: 'fetch', arguments: { id: firstId } });
    const connFetchJson = JSON.parse(connFetch.data.result.content[0].text);
    assert.equal(connFetchJson.id, firstId);
    assert.ok(connFetchJson.text.length > 20);
  });

  test('resources and prompts work', async () => {
    const resList = await rpc('resources/list', {});
    assert.equal(resList.data.result.resources.length, 2);

    const catRes = await rpc('resources/read', { uri: 'olga://catalog' });
    const catParsed = JSON.parse(catRes.data.result.contents[0].text);
    assert.equal(catParsed.lessons.length, 14);

    const guideRes = await rpc('resources/read', { uri: 'olga://guide' });
    assert.equal(guideRes.data.result.contents[0].mimeType, 'text/markdown');
    assert.ok(guideRes.data.result.contents[0].text.includes('Фасции'));

    const prList = await rpc('prompts/list', {});
    assert.equal(prList.data.result.prompts.length, 2);

    const prRec = await rpc('prompts/get', {
      name: 'recommend_practice',
      arguments: { request: 'дыхание и стресс' },
    });
    assert.ok(prRec.data.result.messages[0].content.text.includes('дыхание'));

    const prGuide = await rpc('prompts/get', { name: 'course_guide', arguments: {} });
    assert.ok(prGuide.data.result.messages[0].content.text.includes('ПУТЬ'));
  });

  test('error handling for invalid JSON, unknown method, unknown tool, and missing required arg', async () => {
    const badJsonRes = await fetch(`${baseUrl}/mcp`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: '{bad json',
    });
    assert.equal(badJsonRes.status, 400);
    const badJson = await badJsonRes.json();
    assert.equal(badJson.error.code, -32700);

    const unknownMethod = await rpc('nonexistent/method', {});
    assert.equal(unknownMethod.data.error.code, -32601);

    const unknownTool = await rpc('tools/call', { name: 'does_not_exist', arguments: {} });
    assert.equal(unknownTool.data.result.isError, true);

    const missingArg = await rpc('tools/call', { name: 'search_materials', arguments: {} });
    assert.equal(missingArg.data.result.isError, true);
  });

  test('fuzzy resolveLesson (short & partial) and JSON-RPC batch work cleanly', async () => {
    for (const lookup of ['слепые зоны', 'фасции', 'Дн']) {
      const res = await rpc('tools/call', { name: 'get_lesson', arguments: { lesson: lookup } });
      assert.equal(res.status, 200);
      assert.ok(!res.data.result.isError, `unexpected error for lookup "${lookup}"`);
      const parsed = JSON.parse(res.data.result.content[0].text);
      assert.ok(parsed.id.startsWith('lesson:'));
    }

    const batchRes = await postRpc([
      { jsonrpc: '2.0', id: 1, method: 'ping', params: {} },
      { jsonrpc: '2.0', id: 2, method: 'tools/list', params: {} },
      { jsonrpc: '2.0', id: 3, method: 'tools/call', params: { name: 'list_lessons', arguments: { category: 'systems' } } },
      { jsonrpc: '2.0', id: 4, method: 'tools/call', params: { name: 'get_lesson', arguments: { lesson: 'слепые зоны' } } },
    ]);
    assert.equal(batchRes.status, 200);
    const batchData = await batchRes.json();
    assert.equal(batchData.length, 4);
    assert.deepEqual(batchData[0].result, {});
    assert.equal(batchData[1].result.tools.length, 11);
    assert.ok(JSON.parse(batchData[2].result.content[0].text).lessons.length >= 5);
    assert.equal(JSON.parse(batchData[3].result.content[0].text).id, 'lesson:6');
  });

  test('mixed batches match individual calls for cached, dynamic and error responses', async () => {
    const messages = [
      { id: 'обзор "курса"\n', method: 'tools/call', params: { name: 'get_course_overview' } },
      { id: 0, method: 'tools/call', params: { name: 'search', arguments: { query: 'а', limit: 1 } } },
      { id: 1, method: 'tools/call', params: { name: 'search_materials', arguments: { query: ' а ', limit: 0 } } },
      { id: 2, method: 'tools/call', params: { name: 'search_materials', arguments: { query: 'а', limit: 31 } } },
      { id: 3, method: 'tools/call', params: { name: 'assess_body_system', arguments: { answers: { q1: 1 } } } },
      { id: 4, method: 'tools/call', params: { name: 'unknown' } },
      { id: 5, method: 'tools/call', params: { name: '' } },
      { id: 6, method: 'resources/read', params: { uri: 'olga://guide' } },
      { id: 7, method: 'prompts/get', params: { name: 'course_guide' } },
    ].map((msg) => ({ jsonrpc: '2.0', ...msg }));
    const batch = await postRpc([{ jsonrpc: '2.0', method: 'notifications/initialized' }, ...messages]);
    const replies = await batch.json();
    assert.equal(replies.length, messages.length);
    for (const [index, { id, method, params }] of messages.entries()) {
      const single = await rpc(method, params, id);
      assert.equal(replies[index].id, id);
      assert.deepEqual(replies[index], single.data);
    }
    const searches = replies.slice(1, 4).map((reply) => JSON.parse(reply.result.content[0].text));
    assert.deepEqual(searches.map((search) => search.results.length), [10, 1, 30]);
    assert.equal(searches[1].query, 'а');
    assert.equal(replies[5].result.isError, true);
    assert.equal(replies[6].error.code, -32602);
  });

  test('explicit Content-Length for UTF-8 responses with numeric/string ids and errors', async () => {
    const healthRes = await fetch(`${baseUrl}/health`);
    const healthText = await healthRes.text();
    assert.equal(healthRes.headers.get('transfer-encoding'), null);
    assert.equal(Number(healthRes.headers.get('content-length')), Buffer.byteLength(healthText, 'utf8'));

    const cases = [
      { id: 42, method: 'tools/list', params: {} },
      { id: 'req-overview', method: 'tools/call', params: { name: 'get_course_overview', arguments: {} } },
      { id: 7, method: 'resources/read', params: { uri: 'olga://catalog' } },
      { id: 'req-guide', method: 'prompts/get', params: { name: 'course_guide', arguments: {} } },
      { id: 9, method: 'tools/call', params: { name: 'get_lesson', arguments: { lesson: 'фасции' } } },
      { id: 'req-fetch', method: 'tools/call', params: { name: 'fetch', arguments: { id: 'lesson:6' } } },
      { id: 11, method: 'tools/call', params: { name: 'search_materials', arguments: { query: 'фасции дн', limit: 5 } } },
      { id: 'req-search', method: 'tools/call', params: { name: 'search', arguments: { query: 'фасции' } } },
    ];

    for (const payload of cases) {
      const res = await postRpc({ jsonrpc: '2.0', ...payload });
      assert.equal(res.status, 200);
      assert.equal(res.headers.get('transfer-encoding'), null);
      const text = await res.text();
      assert.equal(Number(res.headers.get('content-length')), Buffer.byteLength(text, 'utf8'));
      const parsed = JSON.parse(text);
      assert.equal(parsed.id, payload.id);
      assert.ok(parsed.result && !parsed.error);
    }

    // Repeated search hit, non-object arguments and empty lessons
    const cachedSearchRes = await rpc('tools/call', {
      name: 'search_materials',
      arguments: { query: 'фасции дн', limit: 5 },
    }, 'req-cached');
    assert.equal(cachedSearchRes.data.id, 'req-cached');

    const badArgsSingle = await rpc('tools/call', { name: 'list_lessons', arguments: ['invalid'] }, 'req-arr-args');
    assert.ok(badArgsSingle.data.result);

    const blankLessonSingle = await rpc('tools/call', { name: 'get_lesson', arguments: { lesson: '   ' } }, 'req-blank-lesson');
    assert.equal(blankLessonSingle.data.result.isError, true);
    assert.ok(JSON.parse(cachedSearchRes.data.result.content[0].text).results.length >= 1);

    const missingLesson = await rpc('tools/call', { name: 'get_lesson', arguments: { lesson: 'does_not_exist' } });
    assert.equal(missingLesson.data.result.isError, true);

    const unknownId = await rpc('tools/call', { name: 'fetch', arguments: { id: 'lesson:999' } });
    assert.equal(unknownId.data.result.isError, true);

    const badCat = await rpc('tools/call', { name: 'list_lessons', arguments: { category: 'nope' } });
    assert.equal(badCat.data.result.isError, true);

    const badUri = await rpc('resources/read', { uri: 'olga://unknown' });
    assert.equal(badUri.data.error.code, -32002);
  });

  test('covers executeTool via batch, transport/error edges, searchToolJsonCache eviction, and server CLI lifecycle', async () => {
    // 1. Comprehensive batch covering all executeTool & handleJsonRpcMessage branches
    const batch1 = await postRpc([
      { jsonrpc: '2.0', id: 1, method: 'initialize', params: { protocolVersion: '1999-01-01' } },
      { jsonrpc: '2.0', method: 'notifications/initialized' },
      { jsonrpc: '2.0', id: 2, method: 'resources/list', params: {} },
      { jsonrpc: '2.0', id: 3, method: 'prompts/list', params: {} },
      { jsonrpc: '2.0', id: 4, method: 'resources/read', params: { uri: 'olga://catalog' } },
      { jsonrpc: '2.0', id: 5, method: 'resources/read', params: { uri: 'olga://guide' } },
      { jsonrpc: '2.0', id: 6, method: 'resources/read', params: {} },
      { jsonrpc: '2.0', id: 7, method: 'prompts/get', params: { name: 'course_guide', arguments: {} } },
      { jsonrpc: '2.0', id: 8, method: 'prompts/get', params: { name: 'recommend_practice', arguments: {} } },
      { jsonrpc: '2.0', id: 9, method: 'prompts/get', params: { name: 'recommend_practice', arguments: { request: 'zzzz_nomatch' } } },
      { jsonrpc: '2.0', id: 10, method: 'prompts/get', params: { name: 'unknown_prompt', arguments: {} } },
      { jsonrpc: '1.0', id: 11, method: 'ping' },
    ]);
    assert.equal(batch1.status, 200);
    const b1 = await batch1.json();
    assert.equal(b1.length, 11);
    assert.equal(b1[0].result.protocolVersion, '2025-03-26');
    assert.equal(b1[5].error.code, -32602);
    assert.equal(b1[7].error.code, -32602);
    assert.ok(b1[8].result.messages[0].content.text.includes('lesson:0'));
    assert.equal(b1[9].error.code, -32602);
    assert.equal(b1[10].error.code, -32600);

    const batch2 = await postRpc([
      { jsonrpc: '2.0', id: 1, method: 'tools/call', params: {} },
      { jsonrpc: '2.0', id: 2, method: 'tools/call', params: { name: 'get_course_overview', arguments: 'bad' } },
      { jsonrpc: '2.0', id: 3, method: 'tools/call', params: { name: 'list_courses', arguments: {} } },
      { jsonrpc: '2.0', id: 4, method: 'tools/call', params: { name: 'list_lessons', arguments: {} } },
      { jsonrpc: '2.0', id: 5, method: 'tools/call', params: { name: 'list_lessons', arguments: { category: 'nope' } } },
      { jsonrpc: '2.0', id: 6, method: 'tools/call', params: { name: 'get_lesson', arguments: { lesson: '6' } } },
      { jsonrpc: '2.0', id: 7, method: 'tools/call', params: { name: 'get_lesson', arguments: {} } },
      { jsonrpc: '2.0', id: 8, method: 'tools/call', params: { name: 'get_lesson', arguments: { lesson: 'nope' } } },
      { jsonrpc: '2.0', id: 9, method: 'tools/call', params: { name: 'list_initiations', arguments: { group: 'course' } } },
      { jsonrpc: '2.0', id: 10, method: 'tools/call', params: { name: 'list_initiations', arguments: { group: 'space' } } },
      { jsonrpc: '2.0', id: 11, method: 'tools/call', params: { name: 'list_initiations', arguments: { group: 'bad' } } },
      { jsonrpc: '2.0', id: 12, method: 'tools/call', params: { name: 'list_daily_practices', arguments: {} } },
      { jsonrpc: '2.0', id: 13, method: 'tools/call', params: { name: 'get_author_and_contact', arguments: {} } },
      { jsonrpc: '2.0', id: 14, method: 'tools/call', params: { name: 'search_materials', arguments: { query: 'фасции', limit: 'bad' } } },
      { jsonrpc: '2.0', id: 15, method: 'tools/call', params: { name: 'search', arguments: { query: 'фасции' } } },
      { jsonrpc: '2.0', id: 16, method: 'tools/call', params: { name: 'search', arguments: {} } },
      { jsonrpc: '2.0', id: 17, method: 'tools/call', params: { name: 'fetch', arguments: { id: 'overview' } } },
      { jsonrpc: '2.0', id: 18, method: 'tools/call', params: { name: 'fetch', arguments: {} } },
      { jsonrpc: '2.0', id: 19, method: 'tools/call', params: { name: 'fetch', arguments: { id: 'missing_id' } } },
      { jsonrpc: '2.0', id: 20, method: 'tools/call', params: { name: 'get_course_overview', arguments: {} } },
    ]);
    assert.equal(batch2.status, 200);
    const b2 = await batch2.json();
    assert.equal(b2.length, 20);
    assert.equal(b2[0].error.code, -32602);
    assert.equal(b2[1].result.isError, true);
    assert.equal(JSON.parse(b2[2].result.content[0].text).total, 3);
    assert.equal(JSON.parse(b2[3].result.content[0].text).total, 14);
    assert.equal(b2[4].result.isError, true);
    assert.equal(JSON.parse(b2[5].result.content[0].text).id, 'lesson:6');
    assert.equal(b2[6].result.isError, true);
    assert.equal(b2[7].result.isError, true);
    assert.ok(JSON.parse(b2[8].result.content[0].text).course.length >= 10);
    assert.ok(JSON.parse(b2[9].result.content[0].text).space.length >= 1);
    assert.equal(b2[10].result.isError, true);
    assert.equal(JSON.parse(b2[11].result.content[0].text).total, 5);
    assert.equal(JSON.parse(b2[12].result.content[0].text).contact.telegramHandle, '@OljCancara');
    assert.ok(JSON.parse(b2[13].result.content[0].text).results.length >= 1);
    assert.ok(JSON.parse(b2[14].result.content[0].text).results.length >= 1);
    assert.equal(b2[15].result.isError, true);
    assert.equal(JSON.parse(b2[16].result.content[0].text).id, 'overview');
    assert.equal(b2[17].result.isError, true);
    assert.equal(b2[18].result.isError, true);

    // 2. HTTP method, path, body, and batch-notification edge cases
    const putRes = await fetch(`${baseUrl}/mcp`, { method: 'PUT' });
    assert.equal(putRes.status, 405);

    const notFoundRes = await fetch(`${baseUrl}/unknown?x=1`);
    assert.equal(notFoundRes.status, 404);

    const emptyPost = await fetch(`${baseUrl}/mcp`, { method: 'POST', body: '' });
    assert.equal(emptyPost.status, 400);

    const oversizedBatch = await postRpc(Array.from({ length: 21 }, (_, i) => ({ jsonrpc: '2.0', id: i + 1, method: 'tools/list' })));
    assert.equal(oversizedBatch.status, 400);
    const oversizedErr = await oversizedBatch.json();
    assert.equal(oversizedErr.error.code, -32600);
    assert.ok(oversizedErr.error.message.includes('batch size exceeds 20'));

    const primPost = await fetch(`${baseUrl}/mcp`, { method: 'POST', body: '123' });
    assert.equal(primPost.status, 400);

    const emptyBatch = await fetch(`${baseUrl}/mcp`, { method: 'POST', body: '[]' });
    assert.equal(emptyBatch.status, 400);

    const notifBatch = await postRpc([{ jsonrpc: '2.0', method: 'notifications/initialized' }]);
    assert.equal(notifBatch.status, 202);

    // Multi-chunk body via http.request (exercises Buffer.concat branch)
    const multiChunkRes = await new Promise((resolve, reject) => {
      const req = httpRequest(`${baseUrl}/mcp`, { method: 'POST', headers: { 'Content-Type': 'application/json' } }, (res) => {
        let data = '';
        res.on('data', (c) => {
          data += c;
        });
        res.on('end', () => resolve({ status: res.statusCode, body: JSON.parse(data) }));
      });
      req.on('error', reject);
      req.write('{"jsonrpc":"2.0",');
      req.end('"id":77,"method":"ping","params":{}}');
    });
    assert.equal(multiChunkRes.status, 200);
    assert.equal(multiChunkRes.body.id, 77);

    // Direct handler mock tests: 413 oversized payload, req error -> 500, and searchToolJsonCache LRU eviction
    const directHandler = createMcpHttpHandler({ publicUrl: PUBLIC_URL });
    const runMock = (url, method, emitFn) =>
      new Promise((resolve) => {
        const req = new EventEmitter();
        req.url = url;
        req.method = method;
        req.headers = { host: '127.0.0.1:8250' };
        req.destroy = () => {};
        const res = {
          headersSent: false,
          statusCode: 200,
          headers: {},
          body: null,
          writeHead(status, headers) {
            this.statusCode = status;
            this.headers = headers;
            this.headersSent = true;
          },
          end(payload = null) {
            this.body = payload;
            resolve(this);
          },
        };
        const p = directHandler(req, res);
        emitFn(req);
        p.catch(() => {});
      });

    const tooLarge = await runMock('/mcp', 'POST', (req) => {
      req.emit('data', Buffer.alloc(270 * 1024));
    });
    assert.equal(tooLarge.statusCode, 413);

    const errRes = await runMock('/mcp', 'POST', (req) => {
      req.emit('error', new Error('simulated stream error'));
    });
    assert.equal(errRes.statusCode, 500);
    assert.equal(JSON.parse(errRes.body).error.code, -32603);

    // 260 unique search queries through direct handler to cover searchToolJsonCache LRU eviction (> 256)
    for (let i = 0; i < 260; i += 1) {
      const r = await runMock('/mcp', 'POST', (req) => {
        req.emit(
          'data',
          Buffer.from(JSON.stringify({ jsonrpc: '2.0', id: i, method: 'tools/call', params: { name: 'search', arguments: { query: `тест_${i}` } } })),
        );
        req.emit('end');
      });
      assert.equal(r.statusCode, 200);
    }

    // 3. CLI entrypoint (isMain) startup + graceful SIGTERM & SIGINT shutdown on ephemeral port 0
    for (const sig of ['SIGTERM', 'SIGINT']) {
      const child = spawn(process.execPath, [fileURLToPath(new URL('../mcp-server/server.mjs', import.meta.url))], {
        env: { ...process.env, HOST: '127.0.0.1', PORT: '0' },
        stdio: ['ignore', 'pipe', 'pipe'],
      });
      const exitInfo = await new Promise((resolve, reject) => {
        let stdout = '';
        const timer = setTimeout(() => {
          child.kill('SIGKILL');
          reject(new Error(`CLI server entrypoint timeout (${sig})`));
        }, 5000);
        child.stdout.on('data', (chunk) => {
          stdout += chunk.toString('utf8');
          if (stdout.includes('olga-mcp listening on')) {
            child.kill(sig);
          }
        });
        child.on('exit', (code, signal) => {
          clearTimeout(timer);
          resolve({ code, signal, stdout });
        });
      });
      assert.equal(exitInfo.code, 0);
      assert.ok(exitInfo.stdout.includes('olga-mcp listening on'));
      assert.ok(exitInfo.stdout.includes(`Received ${sig}, shutting down olga-mcp`));
    }
  });
});

describe('osancara.com PostgreSQL catalog and indexes', () => {
  test('the published homepage matches the catalog, FAQs and redirects', () => {
    const meta = catalogMeta(site);
    const parsed = parseCatalogHtml(readFileSync(HTML_PATH, 'utf8'), PUBLIC_URL, meta);
    assert.deepEqual(site.catalog, parsed);
    assert.ok(site.faqItems.length >= 5);
    assert.ok(site.faqItems.every((q) => q.question.length > 5 && q.answer.length > 10));
    assert.equal(meta.legacyLessonRedirects['lesson-12'], 'dnk-razgovor-s-ney');
    assert.equal(meta.legacyInitiationRedirects['initiation-11'], 'garmonizatsiya-nervnoy-sistemy');
    const tools = readFileSync(new URL('../tools.js', import.meta.url), 'utf8');
    for (const key of site.quiz.systemOrder) {
      assert.ok(tools.includes(JSON.stringify(key) + ':'), `Expected system key ${key} in tools.js`);
      assert.ok(tools.includes(site.quiz.systems[key].lessonUrl), `Expected lesson URL for ${key} in tools.js`);
    }
  });

  test('concurrent refreshes initialize a single catalog with usable search and category indexes', async (t) => {
    const { client, url } = await createTestSchema(t);
    const [first, second] = await Promise.all([refreshCatalog(url), refreshCatalog(url)]);
    assert.deepEqual(first.counts, second.counts);
    assert.equal(first.counts.lessons, 14);
    assert.equal(first.counts.extraCourseLessons, 10);
    assert.equal(first.counts.faqItems, site.faqItems.length);
    assert.ok(first.explainQueryPlan.lessonsByCategory.length > 0);
    const { rows } = await client.query('SELECT count(*)::int AS count FROM search_documents');
    assert.equal(rows[0].count, first.counts.searchDocuments);
    // Small fixtures normally favor a sequential scan. Check which indexes are eligible.
    await client.query('SET enable_seqscan = off');
    for (const [index, sql] of [
      ['lessons_category', "SELECT id FROM lessons WHERE category = 'systems' ORDER BY lesson_index"],
      ['initiations_lesson', "SELECT id FROM initiations WHERE lesson_slug = 'kontakt-s-soboy' ORDER BY sort_order"],
      ['search_documents_text', "SELECT id FROM search_documents WHERE document @@ plainto_tsquery('russian', 'фасции')"],
    ]) {
      const plan = await client.query(`EXPLAIN ${sql}`);
      assert.ok(plan.rows.some(row => row['QUERY PLAN'].includes(index)), `No usable index ${index}`);
    }
    const systems = await client.query("SELECT id FROM lessons WHERE category = 'systems' ORDER BY lesson_index");
    assert.deepEqual(systems.rows.map(row => row.id), site.catalog.lessons.filter(l => l.category === 'systems').map(l => l.id));
  });

  test('Russian full-text search and short substring fallback return the expected materials', async () => {
    assert.equal((await queryDbSearch(undefined, '', 5)).length, 5);
    assert.deepEqual(await queryDbSearch(undefined, 'фасции', 0), []);
    assert.deepEqual(await queryDbSearch(undefined, '!!!', 5), []);
    for (const [query, id] of [['фасции', 'lesson:6'], ['фасц', 'lesson:6'], ['дн', 'lesson:12']]) {
      const hits = await queryDbSearch(undefined, query, 5);
      const lesson = hits.find(row => row.id === id);
      assert.ok(lesson, `Expected ${id} in results for ${query}`);
      assert.equal(lesson.kind, 'lesson');
      assert.equal(lesson.url, site.catalog.lessons.find(row => row.id === id).pageUrl);
      assert.equal(typeof lesson.metadata, 'object');
    }
  });

  test('refresh preserves edited source rows and rolls back an invalid index replacement', async (t) => {
    const { client, url } = await createTestSchema(t);
    await refreshCatalog(url);
    const title = 'Примерпроверки';
    await client.query('UPDATE lessons SET title = $1 WHERE id = $2', [title, 'lesson:6']);
    await refreshCatalog(url);
    const edited = await loadSiteContentFromDb(url, 'https://example.test/');
    assert.equal(edited.catalog.lessons[6].title, title);
    assert.equal(edited.catalog.lessons[6].pageUrl, 'https://example.test/lessons/fastsii-i-slepye-zony/');
    const hits = await queryDbSearch(url, title, 5);
    assert.equal(hits[0].id, 'lesson:6');
    // A duplicate document fails after DELETE, so the previous index must remain available.
    await assert.rejects(refreshCatalogDb(url, (...args) => {
      const [entry] = buildSearchableEntries(...args);
      return [entry, entry];
    }), { code: '23505' });
    assert.deepEqual(await queryDbSearch(url, title, 5), hits);
    await client.query('DELETE FROM site_meta');
    await assert.rejects(loadSiteContentFromDb(url), /missing site_meta/);
  });

  test('PostgreSQL stores lesson, initiation and practice guides, author profile and long-tail queries', async () => {
    const guides = site.lessonGuides;
    assert.equal(Object.keys(guides).length, 14);
    for (const [slug, guide] of Object.entries(guides)) {
      assert.ok(guide.h1Title.length >= 20, `short H1 for ${slug}`);
      assert.ok(guide.answerFirst.length >= 150, `short answerFirst for ${slug}`);
      assert.ok(guide.theoryParagraphs.length >= 3, `few theory paragraphs for ${slug}`);
      assert.ok(guide.benefits.length >= 3 && guide.benefits.length <= 4, `expected 3-4 benefits for ${slug}`);
      assert.ok(Array.isArray(guide.longTailQueries) && guide.longTailQueries.length >= 3, `missing longTailQueries for ${slug}`);
      assert.ok(Array.isArray(guide.relatedPracticeSlugs) && guide.relatedPracticeSlugs.length >= 1, `missing relatedPracticeSlugs for ${slug}`);
      assert.ok(Array.isArray(guide.faq) && guide.faq.length >= 2, `missing faq for ${slug}`);
    }

    const initGuides = site.initiationGuides;
    assert.equal(Object.keys(initGuides).length, 17);
    for (const [slug, ig] of Object.entries(initGuides)) {
      assert.ok(ig.h1Title.length >= 20, `short H1 for initiation ${slug}`);
      assert.ok(ig.answerFirst.length >= 120, `short answerFirst for initiation ${slug}`);
      assert.ok(Array.isArray(ig.whenUseful) && ig.whenUseful.length >= 3, `missing whenUseful for ${slug}`);
      assert.ok(Array.isArray(ig.howItWorks) && ig.howItWorks.length >= 2, `missing howItWorks for ${slug}`);
      assert.ok(Array.isArray(ig.faq) && ig.faq.length >= 2, `missing faq for initiation ${slug}`);
    }

    const pracGuides = site.practiceGuides;
    assert.equal(Object.keys(pracGuides).length, 5);
    for (const [slug, pg] of Object.entries(pracGuides)) {
      assert.ok(pg.h1Title.length >= 20, `short H1 for practice ${slug}`);
      assert.ok(pg.answerFirst.length >= 120, `short answerFirst for practice ${slug}`);
      assert.ok(Array.isArray(pg.whenUseful) && pg.whenUseful.length >= 3, `missing whenUseful for ${slug}`);
      assert.ok(Array.isArray(pg.whyItWorks) && pg.whyItWorks.length >= 2, `missing whyItWorks for ${slug}`);
      assert.ok(Array.isArray(pg.relatedLessonSlugs) && pg.relatedLessonSlugs.length >= 1, `missing relatedLessonSlugs for ${slug}`);
      assert.ok(Array.isArray(pg.faq) && pg.faq.length >= 2, `missing faq for practice ${slug}`);
    }

    const profile = site.authorProfile;
    assert.ok(Array.isArray(profile.extraSameAs));
    assert.ok(profile.jobTitle.length >= 10);
    assert.ok(profile.knowsAbout.length >= 5);
    assert.ok(profile.methodology.length >= 3);
    assert.ok(profile.transparencyPoints.length >= 3);
    assert.ok(Array.isArray(site.reviews));

    // Long-tail full-text queries match both lessons and initiations
    const solarSearch = await queryDbSearch(undefined, 'блок в солнечном сплетении', 5);
    assert.ok(
      solarSearch.some((r) => r.id === 'lesson:3' || r.id === 'initiation:course:4'),
      'expected solar plexus Long-tail search match',
    );
    const nerveSearch = await queryDbSearch(undefined, 'гармонизация нервной системы', 5);
    assert.ok(
      nerveSearch.some((r) => r.id === 'lesson:10' || r.id === 'initiation:course:11'),
      'expected nervous system Long-tail search match',
    );

    const relLessons = site.extraCourseLessons;
    assert.equal(relLessons.length, 10);
    const seg = new Intl.Segmenter('ru', { granularity: 'word' });
    for (const rl of relLessons) {
      const words = [...seg.segment(rl.theoryParagraphs.join(' '))].filter((w) => w.isWordLike).length;
      assert.ok(words >= 300 && words <= 500, `theory word count ${words} out of range for ${rl.slug}`);
      assert.equal(rl.benefits.length, 4, `expected 4 benefits for ${rl.slug}`);
      assert.ok(rl.faq.length >= 2, `expected >= 2 FAQs for ${rl.slug}`);
    }

    const extras = site.courseExtras;
    assert.ok(extras['cherez-otnosheniya']?.initiations?.length === 13);
    assert.ok(extras['cherez-otnosheniya']?.riverOfLife?.stages?.length === 3);
    assert.ok(extras['koridor-solntsestoyaniya']?.items?.length >= 4);
    assert.ok(extras.zoom_meetings?.items?.length >= 3);

    for (const q of ['Река жизни', 'Колесо чувств', 'Золотой шар', 'Коридор Солнцестояния', 'практики для работы с фасциями']) {
      assert.ok((await queryDbSearch(undefined, q, 5)).length >= 1, `expected full-text search hit for "${q}"`);
    }
    assert.ok(guides['fastsii-i-slepye-zony']?.seoTitle?.includes('Практики для работы с фасциями'));
    assert.ok((guides['fastsii-i-slepye-zony']?.howTo?.steps?.length ?? 0) >= 4);
  });

  test('parses sparse HTML and searches catalogs with missing metadata', async () => {
    assert.equal(decodeHtml('&#x110000; &#9999999; &#x41; &#66; &unknown;'), '&#x110000; &#9999999; A B &unknown;');
    assert.equal(decodeHtml(''), '');
    assert.equal(stripTags(''), '');

    const sparseHtml = `
      <article class="lesson-card"><h3>Без атрибутов</h3></article>
      <article class="lesson-card" id="unmapped-lesson" data-category="custom">
        <span class="lesson-badge">Б</span><h3>Урок кастом</h3><p class="card-summary">С</p>
      </article>
      <div class="panel-course"><ul class="init-list">
        <li><span class="init-title">И1</span></li>
        <li id="unmapped-init"><span class="init-title">И2</span></li>
      </ul></div>
      <div class="panel-space"><p class="panel-intro">Интро</p><ul class="init-list">
        <li id="mapped-empty"><span class="init-title">И3</span></li>
      </ul></div></div></div></section>
      <article class="daily-card"><span class="daily-num">99</span><h3>П99</h3><p>Текст</p></article>
      <section id="contact"><h2></h2><p class="contact-text">Текст</p></section>
    `;
    const parsedSparse = parseCatalogHtml(sparseHtml, 'https://example.test/', {
      initiationMeta: { 'mapped-empty': {} },
    });
    assert.equal(parsedSparse.lessons[0].htmlId, null);
    assert.equal(parsedSparse.lessons[0].category, 'unknown');
    assert.equal(parsedSparse.lessons[0].url, 'https://example.test/#catalog');
    assert.equal(parsedSparse.lessons[0].pageUrl, 'https://example.test/#catalog');
    assert.equal(parsedSparse.lessons[1].slug, 'unmapped-lesson');
    assert.equal(parsedSparse.initiations.course[0].url, 'https://example.test/#initiations');
    assert.equal(parsedSparse.initiations.course[0].pageUrl, 'https://example.test/#initiations');
    assert.equal(parsedSparse.initiations.course[1].slug, 'unmapped-init');
    assert.equal(parsedSparse.dailyPractices[0].slug, 'practice-1');
    assert.equal(parsedSparse.contact.telegramHandle, '');
    assert.equal(parsedSparse.courses.length, 0);

    // Sparse catalog index & guide markdown without author quote or lesson id/slug/title/badge
    const customCat = {
      ...parsedSparse,
      courses: [
        {
          slug: 'koridor-solntsestoyaniya',
          title: 'Коридор',
          subtitle: 'Подзаголовок',
          summary: 'Описание',
          format: 'Онлайн',
          paymentNote: 'Оплата',
          telegramUrl: 'https://t.me/OljCancara',
          url: 'https://example.test/courses/koridor-solntsestoyaniya/',
        },
      ],
      lessons: [
        {
          index: 0,
          id: '',
          htmlId: null,
          slug: 's0',
          courseSlug: '',
          category: 'custom',
          categoryLabel: 'Кастом',
          badge: null,
          tags: [],
          title: null,
          summary: 'Кратко альфа бета т1 т2 т3 т4 т5',
          detailsTitle: '',
          details: [],
          searchKeywords: 'альфа бета',
          url: 'https://example.test/#catalog',
          pageUrl: 'https://example.test/#catalog',
          relatedInitiations: [],
        },
        {
          index: 1,
          id: 'lesson:1',
          htmlId: 'h1',
          slug: 's1',
          courseSlug: 'cherez-telo',
          category: 'intro',
          categoryLabel: 'Вводный',
          badge: 'Урок 1',
          tags: ['Видео'],
          title: 'Контакт с собой т1 т2',
          summary: 'Описание',
          detailsTitle: 'Детали',
          details: ['Пункт'],
          searchKeywords: 'днк контакт',
          url: 'https://example.test/#h1',
          pageUrl: 'https://example.test/lessons/s1/',
          relatedInitiations: [],
        },
      ],
      initiations: {
        course: [{ id: 'ic1', htmlId: null, slug: 'ic-s1', title: 'ИК1', meta: 'М1', url: 'https://example.test/#initiations' }],
        space: [{ id: 'is1', htmlId: null, slug: 'is-s1', title: 'ИС1', meta: 'М2', url: 'https://example.test/#initiations' }],
        spaceIntro: 'Интро',
      },
      dailyPractices: [
        { id: 'dp1', number: '01', slug: 'dp-s1', title: 'ДП1', description: 'Описание т6', url: 'https://example.test/#daily' },
      ],
      author: { name: 'Ольга', bio: ['Био'], quote: '', quoteAuthor: '', url: 'https://example.test/#about' },
      contact: { heading: '', text: 'Контакт', telegramUrl: 'https://t.me/OljCancara', telegramHandle: '@OljCancara', ctaLabel: 'Написать', url: 'https://example.test/#contact' },
    };

    const entriesNullGuides = buildSearchableEntries(customCat, null, labels);
    assert.ok(entriesNullGuides.some((e) => e.id === 'contact' && e.title === 'Контакты и доступ к курсу'));

    const entriesEmptyRel = buildSearchableEntries(customCat, {
      lessonGuides: { s0: {} },
      initiationGuides: { 'ic-s1': {}, 'is-s1': {} },
      practiceGuides: { 'dp-s1': {} },
      relationshipsCourse: {},
    }, labels);
    assert.ok(entriesEmptyRel.length >= 6);

    const entriesFullRel = buildSearchableEntries(customCat, {
      lessonGuides: { s1: { h1Title: 'H1', answerFirst: 'AF1', longTailQueries: ['q1'], theoryParagraphs: ['p1'] } },
      initiationGuides: {
        'ic-s1': { h1Title: 'IH1', answerFirst: 'IAF1', whenUseful: ['w1'] },
        'is-s1': { h1Title: 'ISH1', answerFirst: 'ISAF1', whenUseful: ['w2'] },
      },
      practiceGuides: { 'dp-s1': { h1Title: 'PH1', answerFirst: 'PAF1', whenUseful: ['pw1'] } },
      relationshipsCourse: {
        lessons: [{ lessonNumber: 1, badge: 'У1', title: 'Отношения', h1Title: 'H', answerFirst: 'A', slug: 'rel-1' }],
        solsticeHighlights: {},
        zoomMeetings: { title: 'Zoom', schedule: 'Чт', summary: 'Эфиры' },
      },
    }, labels);
    assert.ok(entriesFullRel.some((e) => e.id === 'rel-lesson:1'));
    assert.ok(entriesFullRel.some((e) => e.id === 'course:koridor-solntsestoyaniya'));
    assert.ok(entriesFullRel.some((e) => e.id === 'zoom-meetings'));

    const customIdx = getCatalogIndex(customCat, labels);
    customIdx.visitStamp = 0xffffffff;
    assert.ok(searchCatalog(customCat, 'контакт с собой', 5).length >= 1);
    assert.equal(customIdx.visitStamp, 1);
    assert.ok(searchCatalog(customCat, 'днк', 5).length >= 1);
    // Exercise equal-score matchedTokens tie-breaker in both sort (limit=10) and min-heap (limit=1)
    const tieSort = searchCatalog(customCat, 'т1 т2 т3 т4 т5 т6', 10);
    assert.equal(tieSort[0].matchedTokens, 5);
    const tieHeap = searchCatalog(customCat, 'т1 т2 т3 т4 т5 т6', 1);
    assert.equal(tieHeap[0].matchedTokens, 5);
    // Exercise 1-char & 2-char missing token fallbacks + null query/id defaults
    assert.deepEqual(searchCatalog(customCat, '♛', 5), []);
    assert.deepEqual(searchCatalog(customCat, '♛♜', 5), []);
    assert.ok(searchCatalog(customCat, null, 5).length >= 1);
    assert.equal(fetchCatalogItem(customCat, null), null);

    const realCat = await loadCatalog(PUBLIC_URL);
    assert.ok(searchCatalog(realCat, 'контакт с собой', 5).length >= 1);
    assert.equal(findLessonBySubstring(realCat, 'фасции зоны'), null);
  });

  test('HTTP handlers process multi-chunk requests, edge cases and environment defaults', async () => {
    const prevUrlEnv = process.env.PUBLIC_URL;
    let defaultHandler;
    let envHandler;
    try {
      delete process.env.PUBLIC_URL;
      defaultHandler = createMcpHttpHandler();
      process.env.PUBLIC_URL = PUBLIC_URL;
      envHandler = createMcpHttpHandler();
    } finally {
      if (prevUrlEnv === undefined) delete process.env.PUBLIC_URL;
      else process.env.PUBLIC_URL = prevUrlEnv;
    }

    const invokeHandler = (handler, reqProps, emitFn) =>
      new Promise((resolve) => {
        const req = Object.assign(new EventEmitter(), { headers: {}, destroy() {} }, reqProps);
        const res = {
          statusCode: 0,
          headers: {},
          headersSent: false,
          body: '',
          writeHead(code, hdrs = {}) {
            this.statusCode = code;
            this.headers = hdrs;
            this.headersSent = true;
          },
          end(payload = '') {
            this.body = Buffer.isBuffer(payload) ? payload.toString('utf8') : String(payload);
            resolve(this);
          },
        };
        const p = handler(req, res);
        if (emitFn) emitFn(req);
        p.catch(() => {});
      });

    // Missing url, method, host header -> 404
    const fallback404 = await invokeHandler(defaultHandler, { url: undefined, method: undefined, headers: {} });
    assert.equal(fallback404.statusCode, 404);

    // OPTIONS /mcp/subpath -> 204
    const optSub = await invokeHandler(envHandler, { url: '/mcp/subpath', method: 'OPTIONS', headers: {} });
    assert.equal(optSub.statusCode, 204);

    // Multi-chunk POST body + post-settle 'data'/'end'/'error' events
    const multiChunkPayload = JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'ping' });
    const half = Math.floor(multiChunkPayload.length / 2);
    const multiRes = await invokeHandler(defaultHandler, { url: '/mcp', method: 'POST' }, (req) => {
      req.emit('data', Buffer.from(multiChunkPayload.slice(0, half)));
      req.emit('data', Buffer.from(multiChunkPayload.slice(half)));
      req.emit('end');
      req.emit('end');
      req.emit('data', Buffer.from('ignored'));
      req.emit('error', new Error('ignored after end'));
    });
    assert.equal(multiRes.statusCode, 200);
    assert.deepEqual(JSON.parse(multiRes.body).result, {});

    // Single RPC argument validation and default values
    const singleEdgeCases = [
      { jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name: '' } },
      { jsonrpc: '2.0', id: 2, method: 'tools/call', params: { name: 'get_course_overview', arguments: 'bad' } },
      { jsonrpc: '2.0', id: 3, method: 'tools/call', params: { name: 'get_course_overview', arguments: [1, 2] } },
      { jsonrpc: '2.0', id: 4, method: 'tools/call', params: { name: 'get_course_overview' } },
      { jsonrpc: '2.0', id: 5, method: 'tools/call', params: { name: 'list_lessons', arguments: {} } },
      { jsonrpc: '2.0', id: 6, method: 'tools/call', params: { name: 'get_lesson', arguments: {} } },
      { jsonrpc: '2.0', id: 7, method: 'tools/call', params: { name: 'list_initiations', arguments: {} } },
      { jsonrpc: '2.0', id: 8, method: 'tools/call', params: { name: 'list_initiations', arguments: { group: 'bad' } } },
      { jsonrpc: '2.0', id: 9, method: 'tools/call', params: { name: 'fetch', arguments: { id: 42 } } },
      { jsonrpc: '2.0', id: 10, method: 'tools/call', params: { name: 'search_materials', arguments: { query: 'тело' } } },
      { jsonrpc: '2.0', id: 11, method: 'tools/call', params: { name: 'search_materials', arguments: { query: 'тело', limit: 'bad' } } },
    ];
    for (const msg of singleEdgeCases) {
      const r = await invokeHandler(defaultHandler, { url: '/mcp', method: 'POST' }, (req) => {
        req.emit('data', Buffer.from(JSON.stringify(msg)));
        req.emit('end');
      });
      assert.equal(r.statusCode, 200);
    }

    // Batch RPC edge cases (null item, array arguments, missing arguments, out-of-range integer & numeric-string lesson, default group & limit)
    const batchEdgePayload = [
      null,
      { jsonrpc: '2.0', id: 21, method: 'tools/call', params: { name: 'get_course_overview' } },
      { jsonrpc: '2.0', id: 22, method: 'tools/call', params: { name: 'get_course_overview', arguments: [1] } },
      { jsonrpc: '2.0', id: 23, method: 'tools/call', params: { name: 'get_lesson', arguments: { lesson: 999 } } },
      { jsonrpc: '2.0', id: 24, method: 'tools/call', params: { name: 'get_lesson', arguments: { lesson: '999' } } },
      { jsonrpc: '2.0', id: 25, method: 'tools/call', params: { name: 'list_initiations', arguments: {} } },
      { jsonrpc: '2.0', id: 26, method: 'tools/call', params: { name: 'search_materials', arguments: { query: 'тело' } } },
    ];
    const batchEdgeRes = await invokeHandler(defaultHandler, { url: '/mcp', method: 'POST' }, (req) => {
      req.emit('data', Buffer.from(JSON.stringify(batchEdgePayload)));
      req.emit('end');
    });
    assert.equal(batchEdgeRes.statusCode, 200);
    const batchArr = JSON.parse(batchEdgeRes.body);
    assert.equal(batchArr[0].error.code, -32600);
    assert.equal(batchArr[2].result.isError, true);
    assert.equal(batchArr[3].result.isError, true);
    assert.equal(batchArr[4].result.isError, true);

    // CLI server.mjs env default branches (HOST unset -> 127.0.0.1, PORT unset on 127.0.0.2 -> 8250)
    for (const envOverrides of [
      { HOST: undefined, PORT: '0' },
      { HOST: '127.0.0.2', PORT: undefined, PUBLIC_URL: undefined },
    ]) {
      const childEnv = { ...process.env };
      for (const [k, v] of Object.entries(envOverrides)) {
        if (v === undefined) delete childEnv[k];
        else childEnv[k] = v;
      }
      const child = spawn(process.execPath, [fileURLToPath(new URL('../mcp-server/server.mjs', import.meta.url))], {
        env: childEnv,
        stdio: ['ignore', 'pipe', 'pipe'],
      });
      const code = await new Promise((resolve, reject) => {
        let out = '';
        const t = setTimeout(() => {
          child.kill('SIGKILL');
          reject(new Error('server.mjs default-env CLI timeout'));
        }, 5000);
        child.stdout.on('data', (c) => {
          out += c.toString('utf8');
          if (out.includes('olga-mcp listening on')) child.kill('SIGTERM');
        });
        child.on('exit', (exitCode) => {
          clearTimeout(t);
          resolve(exitCode);
        });
      });
      assert.equal(code, 0);
    }
  });
});
