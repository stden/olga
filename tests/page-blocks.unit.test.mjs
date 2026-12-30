import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import layouts from '../data/page-layouts.json' with { type: 'json' };
import { loadSiteContentFromDb } from '../mcp-server/db.mjs';
import { parseFaqFromHtml, stripTags } from '../mcp-server/catalog.mjs';

const site = await loadSiteContentFromDb();
const root = new URL('../', import.meta.url);
const sitemap = readFileSync(new URL('sitemap.xml', root), 'utf8');
const pages = Array.from(sitemap.matchAll(/<loc>(.*?)<\/loc>/g), ([, url]) => new URL(url))
  .filter(url => url.pathname !== '/')
  .map(url => {
    const html = readFileSync(new URL(`.${url.pathname}index.html`, root), 'utf8');
    const json = html.match(/<script type="application\/ld\+json">([\s\S]*?)<\/script>/)?.[1];
    assert.ok(json, `Missing structured data on ${url.pathname}`);
    const kind = url.pathname.match(/^\/(lesson|practice|initiation)s\/[^/]+\/$/)?.[1];
    return { url, html, kind, graph: JSON.parse(json)['@graph'] };
  });

test('breadcrumb names, URLs and positions match the visible trail on each subpage', () => {
  assert.ok(pages.length > 0);
  for (const { url, html, graph } of pages) {
    const nav = html.match(/<nav class="breadcrumbs"[^>]*>(.*?)<\/nav>/s)?.[1];
    assert.ok(nav, url.pathname);
    const trail = Array.from(nav.matchAll(/<a href="([^"]+)">(.*?)<\/a>|<span>(.*?)<\/span>/gs),
      ([, href, label, current], index) => ({
        '@type': 'ListItem',
        position: index + 1,
        name: stripTags(label ?? current),
        item: href ? new URL(href, url).href : url.href,
      }));
    assert.ok(trail.length >= 2, url.pathname);
    assert.deepEqual(graph.find(node => node['@type'] === 'BreadcrumbList')?.itemListElement, trail, url.pathname);
  }
});

test('FAQ structured data matches the visible questions and answers in order', () => {
  for (const { url, html, graph } of pages) {
    const cards = html.matchAll(/<details class="lesson-details"[^>]*>\s*<summary>(.*?)<\/summary>(.*?)<\/details>/gs);
    const questions = Array.from(cards, ([, question, answer]) => ({
      '@type': 'Question',
      name: stripTags(question),
      acceptedAnswer: { '@type': 'Answer', text: stripTags(answer) },
    }));
    assert.equal(html.match(/class="faq-list"/g)?.length ?? 0, questions.length ? 1 : 0, url.pathname);
    for (const question of questions) assert.ok(question.name && question.acceptedAnswer.text, url.pathname);
    const entities = graph.filter(node => node['@type'] === 'FAQPage');
    assert.deepEqual(entities.map(node => node.mainEntity), questions.length ? [questions] : [], url.pathname);
  }
});

test('HowTo steps and positions match the ordered lists on material and starter pages', () => {
  assert.ok(pages.some(page => page.kind === 'practice'));
  for (const { html, graph, kind, url } of pages) {
    const lists = Array.from(html.matchAll(/<ol class="(?:bullet|step)-list">(.*?)<\/ol>/gs), match => match[1]);
    const entities = graph.filter(node => node['@type'] === 'HowTo');
    const starter = url.pathname === '/start/';
    if (kind === 'practice' || starter) assert.equal(lists.length, 1, url.pathname);
    assert.ok(lists.length <= 1, url.pathname);
    assert.equal(entities.length, lists.length, url.pathname);
    if (!lists.length) continue;
    const [list] = lists;
    // The starter page has editorial summaries for the same sequence of links.
    const steps = starter ? site.intro.steps : Array.from(list.matchAll(/<li><strong>(.*?):<\/strong>(.*?)<\/li>/gs),
      ([, name, text]) => ({ name: stripTags(name), text: stripTags(text) }));
    assert.ok(steps.length > 0 && steps.every(step => step.name && step.text), url.pathname);
    assert.equal(steps.length, list.match(/<li>/g)?.length, url.pathname);
    assert.deepEqual(entities[0].step,
      steps.map((step, index) => ({ '@type': 'HowToStep', position: index + 1, ...step })), url.pathname);
  }
});

test('material sections, contents links and optional structured data follow the configured layout', () => {
  const navigable = new Set(['theory', 'benefits', 'related', 'faq', 'access']);
  for (const { html, kind, graph, url } of pages) {
    if (!kind) continue;
    const layout = layouts[kind];
    const ids = Array.from(html.matchAll(/\sid="([^"]+)"/g), ([, id]) => id);
    assert.deepEqual(ids, [...new Set(ids)], url.pathname);
    for (const [, target] of html.matchAll(/href="#([^"]+)"/g)) {
      assert.ok(ids.includes(target), `${url.pathname}#${target}`);
    }
    assert.doesNotMatch(html, /<(ol|ul|p)\b[^>]*>\s*<\/\1>/, url.pathname);
    const sections = { faq: html.indexOf('class="faq-list"'), howTo: html.indexOf('<ol class="bullet-list">') };
    const blocks = layout.filter(name => sections[name] >= 0);
    const entities = graph.map(node => node['@type']).filter(type => type === 'FAQPage' || type === 'HowTo');
    assert.deepEqual(entities, blocks.map(name => name === 'faq' ? 'FAQPage' : 'HowTo'), url.pathname);
    assert.deepEqual(blocks, blocks.toSorted((a, b) => sections[a] - sections[b]), url.pathname);

    if (kind === 'practice') continue;
    const nav = html.match(/<nav class="related-links"[^>]*>(.*?)<\/nav>/s)?.[1];
    assert.ok(nav, url.pathname);
    const links = Array.from(nav.matchAll(/href="#([^"]+)"/g), ([, anchor]) => anchor);
    const expected = layout.filter(name => navigable.has(name) && ids.includes(name));
    for (const required of ['related', 'access']) assert.ok(expected.includes(required), url.pathname);
    if (sections.faq >= 0) assert.ok(expected.includes('faq'), url.pathname);
    assert.deepEqual(ids.filter(id => navigable.has(id)), expected, url.pathname);
    assert.deepEqual(links, ['overview', ...expected], url.pathname);
  }
});

test('homepage FAQ parsing rejects missing and empty sections and decodes card text', () => {
  assert.throws(() => parseFaqFromHtml('<main></main>'), /Could not find/);
  assert.throws(() => parseFaqFromHtml('<section id="faq"></section>'), /No FAQ items/);
  const html = `<section id="faq">
    <details><summary></summary><div class="details-body">Skipped</div></details>
    <details><summary>A &amp; B?</summary><div class="details-body"><p>1 &lt; 2</p></div></details>
    <details><summary>Когда?</summary><div class="details-body">Завтра</div></details>
  </section>`;
  assert.deepEqual(parseFaqFromHtml(html), [
    { question: 'A & B?', answer: '1 < 2' },
    { question: 'Когда?', answer: 'Завтра' },
  ]);
});

test('theory articles connect the reading list, full text and cited course materials', () => {
  const { articles } = site;
  const published = new Map(pages.map(page => [page.url.pathname, page]));
  const hub = published.get('/articles/');
  assert.ok(hub, 'Missing /articles/ in sitemap');
  const items = hub.graph.find(node => node['@type'] === 'CollectionPage').mainEntity;
  assert.deepEqual(items.itemListElement.map(item => item.url),
    articles.map(item => new URL(item.slug + '/', hub.url).href));
  const corpus = readFileSync(new URL('llms-full.txt', root), 'utf8');
  for (const article of articles) {
    const path = '/articles/' + article.slug + '/';
    assert.ok(hub.html.includes('href="' + path + '"'), path);
    const { html, graph } = published.get(path);
    const entity = graph.find(node => node['@type'] === 'Article');
    assert.equal(entity.headline, article.title);
    assert.deepEqual(entity.isBasedOn, article.links.map(link => new URL(link.url, hub.url).href));
    const visible = stripTags(html);
    for (const text of [article.lead, ...article.sections.flatMap(s => [s.title, ...s.paragraphs]),
      article.exercise.title, article.exercise.text]) {
      assert.ok(visible.includes(text), path + ' missing ' + text);
      assert.ok(corpus.includes(text), 'Missing article text in llms-full.txt for ' + path);
    }
    for (const link of article.links) {
      assert.ok(published.has(link.url), link.url);
      assert.ok(html.includes('href="' + link.url + '"'), path + ' missing ' + link.url);
    }
  }
});
