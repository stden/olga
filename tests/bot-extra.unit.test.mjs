import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import * as bot from './fixtures/bot.mjs';
import { createTestSchema } from './fixtures/pg.mjs';

test('the public PostgreSQL catalog supplies all seven daily messages in order', async t => {
  const { client, url } = await createTestSchema(t);
  await client.query(readFileSync(new URL('../data/catalog.sql', import.meta.url), 'utf8'));
  const { rows } = await client.query(`
    SELECT key, value FROM site_copy WHERE section = 'bot' AND key LIKE 'WARMUP_%' ORDER BY key
  `);
  assert.equal(rows.length, 7);
  assert.ok(rows.every(({ value }) => value.trim() && !value.includes('вылечит')));
  const db = await bot.initBotDb(url);
  t.after(() => db.end());
  const start = 1_796_820_000_000;
  const chatId = 2 ** 48 + 12345;
  assert.equal(await bot.registerSubscriber(db, chatId, start), 'started');
  let delivery = start;
  for (const [index, { key, value }] of rows.entries()) {
    const day = index + 1;
    assert.equal(key, 'WARMUP_' + day);
    assert.deepEqual(await bot.getDueWarmupMessages(db, delivery + 3_600_000), []);
    delivery += 25 * 3_600_000;
    assert.deepEqual(await bot.getDueWarmupMessages(db, delivery), [{ chatId, day, text: value }]);
    await bot.markStepSent(db, chatId, day, delivery);
  }
  assert.equal(await bot.registerSubscriber(db, chatId, delivery), 'completed');
});

test('migration bounds progress and resubscription never repeats delivered days', async t => {
  const { client, url } = await bot.createBotSchema(t);
  await client.query(`
    CREATE TABLE subscribers (chat_id BIGINT PRIMARY KEY, first_name TEXT, last_sent_day INTEGER);
    INSERT INTO subscribers VALUES (101, 'A', 3), (102, 'B', 99), (103, 'C', -1);
  `);
  const db = await bot.initBotDb(url);
  t.after(() => db.end());
  const migrated = await db.query('SELECT chat_id, last_sent_day, next_send_at_ms FROM subscribers ORDER BY chat_id');
  assert.deepEqual(migrated.rows, [
    { chat_id: '101', last_sent_day: '3', next_send_at_ms: null },
    { chat_id: '102', last_sent_day: '7', next_send_at_ms: null },
    { chat_id: '103', last_sent_day: '0', next_send_at_ms: null },
  ]);
  assert.equal(await bot.registerSubscriber(db, 102, 1_000_000), 'completed');
  assert.equal(await bot.registerSubscriber(db, 101, 1_000_000), 'started');
  assert.equal(await bot.registerSubscriber(db, 101, 1_000_500), 'active');
  await bot.stopSubscriber(db, 101);
  assert.equal(await bot.registerSubscriber(db, 101, 1_001_000), 'started');
  for (let day = 4; day <= 7; day += 1) {
    await bot.markStepSent(db, 101, day, 1_001_000 + day * 90_000_000);
  }
  assert.equal(await bot.registerSubscriber(db, 101, 2_000_000_000), 'completed');
});

test('an incompatible legacy table is restored if the migration fails after renaming', async t => {
  const { client, url } = await bot.createBotSchema(t);
  await client.query("CREATE TABLE subscribers (first_name TEXT); INSERT INTO subscribers VALUES ('test')");
  await assert.rejects(() => bot.initBotDb(url), { code: '42703' });
  assert.deepEqual((await client.query('SELECT * FROM subscribers')).rows, [{ first_name: 'test' }]);
  assert.equal((await client.query("SELECT to_regclass('legacy_subscribers') AS backup")).rows[0].backup, null);
});

test('invalid chats and empty messages are ignored and addressed commands reach the right recipient', async t => {
  const { url } = await bot.createBotSchema(t);
  const db = await bot.initBotDb(url);
  t.after(() => db.end());
  const sentGuides = [];
  const sentTexts = [];
  const delivery = {
    sendGuide: async id => sentGuides.push(id),
    sendText: async (id, text) => sentTexts.push({ id, text }),
  };
  await bot.handleMessage(db, null, delivery);
  await bot.handleMessage(db, { chat: { type: 'group', id: 1 }, text: '/start' }, delivery);
  await bot.handleMessage(db, { chat: { type: 'private', id: 'bad' }, text: '/guide' }, delivery);
  for (const text of ['/start', '/guide@ExampleBot', '/series', '/stop', undefined, 'привет']) {
    await bot.handleMessage(db, { chat: { type: 'private', id: 500 }, text }, delivery);
  }
  assert.deepEqual(sentGuides, [500, 500]);
  assert.deepEqual(sentTexts, [{ id: 500, text: 'series_started' }, { id: 500, text: 'stop_reply' }]);
});

function update(update_id, id, text) {
  return { update_id, message: { chat: { type: 'private', id }, text } };
}

function mockTelegram(t, handler) {
  const fetch = globalThis.fetch;
  t.after(() => { globalThis.fetch = fetch; });
  globalThis.fetch = async (url, init) => {
    const method = url.split('/').pop();
    const body = method === 'sendDocument' ? init.body : JSON.parse(init.body);
    const { status = 200, result = true, ok = status === 200 } = handler(method, body);
    return { status, ok, json: async () => ({ ok: status === 200, result }) };
  };
}

test('polling retries and drains a full batch before delivery, pausing blocked chats only', async t => {
  const { client, url } = await bot.createBotSchema(t);
  const db = await bot.initBotDb(url);
  t.after(() => db.end());
  const due = Date.now() - 100_000;
  await db.query('INSERT INTO subscribers VALUES (701, 0, $1), (702, 0, $1), (703, 0, $1)', [due]);
  const dir = mkdtempSync(join(tmpdir(), 'olga-pg-guide-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const pdfPath = join(dir, 'guide.pdf');
  writeFileSync(pdfPath, '%PDF-1.4 test');

  const offsets = [];
  const deliveries = [];
  const documents = [];
  mockTelegram(t, (method, body) => {
    if (method === 'getUpdates') {
      offsets.push(body.offset);
      switch (offsets.length) {
        case 1: return { status: 502 };
        case 2: return { result: Array.from({ length: 100 }, (_, i) => ({ update_id: i })) };
        case 3: return { result: [update(100, 601, '/start'), update(101, 699, '/series')] };
        case 4: return { result: [] };
        default:
          process.emit('SIGTERM');
          return { status: 500 };
      }
    }
    if (method === 'sendDocument') documents.push(body);
    if (method === 'sendMessage') {
      deliveries.push([offsets.length, body.chat_id]);
      if (body.chat_id === 699) return { status: 500, ok: true };
      if (body.chat_id === 702) return { status: 403 };
      if (body.chat_id === 703) return { status: 500 };
    }
    return {};
  });
  await bot.startBot({ token: 'test-token', databaseUrl: url, pdfPath, retryDelayMs: 1 });
  assert.deepEqual(offsets, [0, 0, 100, 102, 102]);
  assert.equal(documents.length, 1);
  assert.equal(documents[0].get('caption'), 'guide_caption');
  assert.equal(documents[0].get('chat_id'), '601');
  assert.equal(await documents[0].get('document').text(), '%PDF-1.4 test');
  assert.deepEqual(deliveries, [[3, 699], [3, 701], [3, 702], [3, 703]]);
  const { rows } = await client.query('SELECT * FROM subscribers WHERE chat_id >= 701 ORDER BY chat_id');
  assert.equal(rows[0].last_sent_day, '1');
  assert.ok(Number(rows[0].next_send_at_ms) > due);
  assert.equal(rows[1].next_send_at_ms, null);
  assert.equal(rows[2].next_send_at_ms, String(due));
});

test('shutdown during a missing PDF reply skips later commands in the same batch', async t => {
  const { url } = await bot.createBotSchema(t);
  const messages = [];
  mockTelegram(t, (method, body) => {
    if (method === 'getUpdates') return { result: [update(20, 602, '/guide'), update(21, 603, '/guide')] };
    messages.push([body.chat_id, body.text]);
    process.emit('SIGINT');
    return {};
  });
  await bot.startBot({ token: 'test-token', databaseUrl: url, pdfPath: '', retryDelayMs: 1 });
  assert.deepEqual(messages, [[602, 'pdf_missing_reply']]);
});

test('shutdown during warmup preserves undelivered steps', async t => {
  const { url } = await bot.createBotSchema(t);
  const db = await bot.initBotDb(url);
  t.after(() => db.end());
  await db.query('INSERT INTO subscribers VALUES (801, 0, 0), (802, 0, 0)');
  const recipients = [];
  mockTelegram(t, (method, body) => {
    if (method === 'getUpdates') return { result: [] };
    recipients.push(body.chat_id);
    process.emit('SIGINT');
    return {};
  });
  await bot.startBot({ token: 'test-token', databaseUrl: url, retryDelayMs: 1 });
  assert.deepEqual(recipients, [801]);
  assert.deepEqual(await bot.getDueWarmupMessages(db), [{ chatId: 802, day: 1, text: 'Practice 1' }]);
});

test('test schemas require their own database even when DATABASE_URL is present', async t => {
  const previous = process.env.TEST_DATABASE_URL;
  delete process.env.TEST_DATABASE_URL;
  try {
    await assert.rejects(createTestSchema(t), /TEST_DATABASE_URL/);
  } finally {
    process.env.TEST_DATABASE_URL = previous;
  }
});
