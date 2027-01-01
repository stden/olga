import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import pg from 'pg';
import { invalidateCatalogCache, loadCatalog, loadSiteFromDb, refreshCatalog } from '../mcp-server/catalog.mjs';
import { closePools, databaseUrl, loadSiteContentFromDb, queryDbSearch, refreshCatalogDb } from '../mcp-server/db.mjs';
import { renderClient } from '../mcp-server/client.mjs';
import { createTestSchema } from './fixtures/pg.mjs';

const origin = 'https://example.org';

async function workingCopy(t) {
  const schema = await createTestSchema(t);
  const { counts } = await refreshCatalog(schema.url);
  assert.ok(counts.searchDocuments > counts.lessons);
  return schema;
}

function overrideDatabaseUrl(t, url) {
  const original = process.env.DATABASE_URL;
  t.after(() => {
    if (original === undefined) delete process.env.DATABASE_URL;
    else process.env.DATABASE_URL = original;
  });
  process.env.DATABASE_URL = url;
}

test('explicit database URL overrides the environment and the local URL file is the last fallback', t => {
  const dir = mkdtempSync(join(tmpdir(), 'olga-pg-config-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const file = join(dir, 'catalog.url');
  overrideDatabaseUrl(t, 'postgresql:///environment');
  assert.equal(databaseUrl('postgresql:///explicit', file), 'postgresql:///explicit');
  assert.equal(databaseUrl(undefined, file), 'postgresql:///environment');
  delete process.env.DATABASE_URL;
  assert.throws(() => databaseUrl(undefined, file), { code: 'ENOENT' });
  writeFileSync(file, 'postgresql:///local\n');
  assert.equal(databaseUrl(undefined, file), 'postgresql:///local');
});

test('reindexing retains edits to articles, author, quiz, copy and linked contacts', async t => {
  const { url, client } = await workingCopy(t);
  const before = await loadSiteFromDb(url, origin);
  const oldHandle = before.catalog.contact.telegramHandle;
  await client.query(`
    UPDATE site_meta SET author_name = 'Example (Author)', telegram_url = 'https://t.me/ExampleAuthor';
    UPDATE author_profile SET telegram_bot_url = 'https://t.me/ExampleBot?start=guide';
    UPDATE author_bio SET paragraph = 'New biography uniqueauthorword' WHERE sort_order = 0;
    UPDATE articles SET title = 'Revised article' WHERE sort_order = 0;
    UPDATE site_sections SET payload = jsonb_set(payload::jsonb, '{systems,nervous,label}', '"Revised quiz"') WHERE name = 'quiz';
    UPDATE site_copy SET value = '{author} & {telegramHandle}' WHERE section = 'home' AND key = 'heroAlt';
    UPDATE site_copy SET value = 'Section' WHERE section = 'catalog' AND key = 'category';
  `);
  await refreshCatalog(url);
  const site = await loadSiteFromDb(url, origin);
  assert.equal(site.articles[0].title, 'Revised article');
  assert.equal(site.catalog.author.bio[0], 'New biography uniqueauthorword');
  assert.equal(site.catalog.author.name, 'Example (Author)');
  assert.equal(site.catalog.contact.telegramHandle, '@ExampleAuthor');
  assert.ok(site.catalog.courses.every(c => c.telegramUrl === site.catalog.contact.telegramUrl));
  assert.equal(site.copy.home.heroAlt, 'Example Author & @ExampleAuthor');
  assert.equal(site.quiz.botUrl, site.authorProfile.telegramBotUrl);
  assert.equal(site.copy.bot, undefined);
  assert.ok(!JSON.stringify(site).includes(oldHandle));
  assert.ok(!JSON.stringify(site).includes(before.quiz.botUrl));
  assert.ok(renderClient(site)['contact-config.js'].includes('ExampleAuthor'));
  assert.ok(renderClient(site)['tools.js'].includes('Revised quiz'));
  assert.ok((await queryDbSearch(url, 'uniqueauthorword')).some(row => row.kind === 'author'));
  assert.ok((await queryDbSearch(url, '', 1))[0].text.includes('Section:'));
});

test('rebuilding a catalog keeps private bot data out of pages, client scripts and search', async t => {
  const { url, client } = await workingCopy(t);
  const schema = new URL('../scripts/telegram-bot-rs/schema.sql', import.meta.url);
  await client.query(readFileSync(schema, 'utf8'));
  await client.query(`
    INSERT INTO subscribers (chat_id, last_sent_day) VALUES (74628100319, 3);
    INSERT INTO chat_history (chat_id, role, content, created_at_ms)
      VALUES (74628100319, 'user', 'privatechatmarker', 100);
    UPDATE site_copy SET value = 'privatereplymarker' WHERE section = 'bot' AND key = 'HELP_REPLY';
  `);
  await refreshCatalog(url);
  const site = await loadSiteFromDb(url, origin);
  const docs = await queryDbSearch(url, '');
  assert.ok(docs.length > 0);
  assert.doesNotMatch(JSON.stringify([site, renderClient(site), docs]),
    /74628100319|privatechatmarker|privatereplymarker/);
  const { rows } = await client.query(`
    SELECT last_sent_day, content FROM subscribers JOIN chat_history USING (chat_id)
  `);
  assert.deepEqual(rows, [{ last_sent_day: '3', content: 'privatechatmarker' }]);
});

test('a failed first install rolls back the schema so the next attempt can initialize it', async t => {
  const { url, client } = await createTestSchema(t);
  await assert.rejects(refreshCatalogDb(url, () => [{}]), { code: '23502' });
  assert.equal((await client.query("SELECT to_regclass('site_meta') AS table_name")).rows[0].table_name, null);
  const { counts } = await refreshCatalog(url);
  assert.ok(counts.searchDocuments > 0);
  assert.equal((await queryDbSearch(url, '')).length, counts.searchDocuments);
});

test('failed search rebuild rolls back and never replaces an existing catalog', async t => {
  const { url, client } = await workingCopy(t);
  const original = await queryDbSearch(url, '');
  await assert.rejects(refreshCatalogDb(url, () => [{}]), { code: '23502' });
  assert.deepEqual(await queryDbSearch(url, ''), original);
  await assert.rejects(client.query("UPDATE site_sections SET payload = 'oops'"), { code: '22P02' });
  await client.query('UPDATE author_profile SET telegram_bot_url = NULL; DELETE FROM author_bio; DELETE FROM testimonials');
  const site = await loadSiteFromDb(url, origin);
  assert.equal(site.quiz.botUrl, null);
  assert.deepEqual(site.catalog.author.bio, []);
  assert.deepEqual(site.reviews, []);
  assert.equal((await refreshCatalog(url)).counts.testimonials, 0);
});

test('a missing author profile rejects reads and rebuilds without overwriting the search index', async t => {
  const { url, client } = await workingCopy(t);
  const original = await queryDbSearch(url, '');
  await client.query('DELETE FROM author_profile');
  await assert.rejects(loadSiteContentFromDb(url), /missing site_meta or author_profile/);
  await assert.rejects(refreshCatalog(url), /missing site_meta or author_profile/);
  assert.deepEqual(await queryDbSearch(url, ''), original);
});

test('catalog cache shares reads, retries failures and reloads edits on invalidation or expiry', async t => {
  const { url, client } = await createTestSchema(t);
  t.after(closePools);
  overrideDatabaseUrl(t, url);
  const originalTtl = process.env.CATALOG_CACHE_TTL_MS;
  t.after(() => {
    if (originalTtl === undefined) delete process.env.CATALOG_CACHE_TTL_MS;
    else process.env.CATALOG_CACHE_TTL_MS = originalTtl;
  });
  invalidateCatalogCache();
  t.after(invalidateCatalogCache);
  await assert.rejects(loadCatalog(origin), { code: '42P01' });
  await refreshCatalog(url);
  const [first, shared] = await Promise.all([loadCatalog(origin), loadCatalog(origin)]);
  assert.equal(shared, first);
  await client.query("UPDATE site_meta SET author_name = 'Revised author'");
  assert.equal(await loadCatalog(origin), first);
  invalidateCatalogCache();
  const revised = await loadCatalog(origin);
  assert.equal(revised.author.name, 'Revised author');
  await client.query("UPDATE site_meta SET author_name = 'Updated again'");
  const baseNow = Date.now();
  let fakeNow = baseNow + 6000;
  t.mock.method(Date, 'now', () => fakeNow);
  assert.equal((await loadCatalog(origin)).author.name, 'Revised author');
  fakeNow = baseNow + 61_000;
  assert.equal((await loadCatalog(origin)).author.name, 'Updated again');
  process.env.CATALOG_CACHE_TTL_MS = '1000';
  invalidateCatalogCache();
  assert.equal((await loadCatalog(origin)).author.name, 'Updated again');
  await client.query("UPDATE site_meta SET author_name = 'Custom TTL author'");
  fakeNow = baseNow + 62_500;
  assert.equal((await loadCatalog(origin)).author.name, 'Custom TTL author');
  assert.equal((await loadCatalog()).site.url, 'http://osancara.com');
});

test('database pools log asynchronous errors and reopen cleanly after closePools', async t => {
  const { url } = await createTestSchema(t);
  t.after(closePools);
  await closePools();
  const errors = [];
  t.mock.method(console, 'error', (...args) => errors.push(args));
  let capturedPool;
  const origOn = pg.Pool.prototype.on;
  t.mock.method(pg.Pool.prototype, 'on', function onPoolEvent(event, listener) {
    if (event === 'error') capturedPool = this;
    return origOn.call(this, event, listener);
  });
  await refreshCatalog(url);
  await loadSiteContentFromDb(url);
  assert.ok(capturedPool);
  capturedPool.emit('error', new Error('simulated pool error'));
  assert.equal(errors.length, 1);
  assert.equal(errors[0][0], 'Unexpected PostgreSQL pool error:');
  assert.equal(errors[0][1].message, 'simulated pool error');
  await closePools();
  assert.ok(await loadSiteContentFromDb(url));
});

test('contact changes preserve course overrides and keep tracking parameters out of handles', async t => {
  const { url, client } = await workingCopy(t);
  const ownLink = 'https://t.me/SeparateContact';
  await client.query("UPDATE courses SET telegram_url = $1 WHERE slug = 'cherez-telo'", [ownLink]);
  const publicContacts = {
    email: 'public@example.org',
    socialLinks: [{ label: 'A "quoted" label', url: 'https://example.org/', memo: 'editor-only field' }],
  };
  await client.query("UPDATE site_sections SET payload = $1 WHERE name = 'publicContacts'", [publicContacts]);
  for (const suffix of ['?ref=site', '#profile', '']) {
    const { rows: [meta] } = await client.query(
      'UPDATE site_meta SET telegram_url = $1 RETURNING telegram_handle, cta_label',
      ['https://t.me/CourseAuthor' + suffix]);
    assert.equal(meta.telegram_handle, '@CourseAuthor');
    assert.ok(meta.cta_label.includes(meta.telegram_handle));
    assert.ok(!meta.cta_label.includes('ref=site'));
  }
  await assert.rejects(client.query("UPDATE site_meta SET telegram_url = 'https://example.org/'"), /Invalid public Telegram URL/);
  const site = await loadSiteFromDb(url, origin);
  assert.equal(site.catalog.contact.telegramUrl, 'https://t.me/CourseAuthor');
  assert.equal(site.catalog.courses.find(c => c.slug === 'cherez-telo').telegramUrl, ownLink);
  const config = renderClient(site)['contact-config.js'];
  assert.match(config, /public@example\.org/);
  assert.ok(config.includes(JSON.stringify(publicContacts.socialLinks[0].label)));
  assert.ok(!config.includes('editor-only field'));
});
