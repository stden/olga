import { fileURLToPath } from 'node:url';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import * as bot from './fixtures/bot.mjs';

const day = 24 * 60 * 60 * 1000;
const chatId = 123;
const message = (text, type = 'private') => ({ chat: { id: chatId, type }, text });

async function openBot(context) {
  const { url } = await bot.createBotSchema(context);
  const db = await bot.initBotDb(url);
  context.after(() => db.end());
  return db;
}

test('a late send restarts the daily interval and never bursts through the backlog', async (context) => {
  const db = await openBot(context);
  const start = Date.now();
  const late = start + 9 * day;
  await bot.registerSubscriber(db, chatId, start);
  assert.deepEqual(await bot.getDueWarmupMessages(db, late), [{ chatId, day: 1, text: 'Practice 1' }]);

  await bot.markStepSent(db, chatId, 1, late);
  assert.deepEqual(await bot.getDueWarmupMessages(db, late + 60_000), []);
  assert.deepEqual(await bot.getDueWarmupMessages(db, late + day), [{ chatId, day: 2, text: 'Practice 2' }]);
});

test('completed series does not replay after reopening the database', async (context) => {
  const { url } = await bot.createBotSchema(context);
  const db = await bot.initBotDb(url);
  const start = Date.now();
  try {
    await bot.registerSubscriber(db, chatId, start);
    for (let step = 1; step <= 7; step += 1) {
      const now = start + step * day;
      assert.deepEqual(await bot.getDueWarmupMessages(db, now), [{ chatId, day: step, text: 'Practice ' + step }]);
      await bot.markStepSent(db, chatId, step, now);
    }
  } finally {
    await db.end();
  }

  const reopened = await bot.initBotDb(url);
  context.after(() => reopened.end());
  assert.equal(await bot.registerSubscriber(reopened, chatId, start + 8 * day), 'completed');
  assert.deepEqual(await bot.getDueWarmupMessages(reopened, start + 30 * day), []);
});

test('the guide works without joining the optional sequence and /stop prevents scheduled sends', async (context) => {
  const db = await openBot(context);
  const start = Date.now();
  const received = [];
  const delivery = {
    sendGuide: async () => { received.push('guide'); },
    sendText: async (_chatId, text) => { received.push(text); },
  };

  await bot.handleMessage(db, null, delivery, start);
  await bot.handleMessage(db, message(''), delivery, start);
  await bot.handleMessage(db, message('/unknown'), delivery, start);
  await bot.handleMessage(db, message('/start from_website'), delivery, start);
  await bot.handleMessage(db, message('/start from_website'), delivery, start);
  assert.deepEqual(received, ['guide', 'guide']);
  assert.equal((await db.query('SELECT chat_id FROM subscribers')).rowCount, 0);

  await bot.handleMessage(db, message('/series', 'group'), delivery, start);
  assert.equal((await db.query('SELECT chat_id FROM subscribers')).rowCount, 0);

  await bot.handleMessage(db, message('/series'), delivery, start);
  await bot.handleMessage(db, message('/series'), delivery, start + 30_000);
  assert.deepEqual(received.slice(2), ['series_started', 'series_active']);
  assert.deepEqual(await bot.getDueWarmupMessages(db, start + day - 1), []);
  assert.deepEqual((await bot.getDueWarmupMessages(db, start + day)).map(item => item.day), [1]);

  await bot.handleMessage(db, message('/stop'), delivery, start + day);
  assert.equal(received.at(-1), 'stop_reply');
  assert.deepEqual(await bot.getDueWarmupMessages(db, start + 20 * day), []);

  await bot.handleMessage(db, message('/series'), delivery, start + 20 * day);
  assert.deepEqual(await bot.getDueWarmupMessages(db, start + 20 * day), []);
  assert.deepEqual((await bot.getDueWarmupMessages(db, start + 21 * day)).map(item => item.day), [1]);
});

test('legacy subscribers need explicit opt-in again and keep prior progress', async (context) => {
  const { url, client } = await bot.createBotSchema(context);
  await client.query(`
    CREATE TABLE subscribers (
      chat_id BIGINT PRIMARY KEY,
      first_name TEXT NOT NULL DEFAULT '',
      started_at_ms BIGINT NOT NULL,
      last_sent_day INTEGER NOT NULL DEFAULT -1,
      active INTEGER NOT NULL DEFAULT 1
    );
    INSERT INTO subscribers VALUES (123, 'A first name', 0, 3, 1);
  `);

  const db = await bot.initBotDb(url);
  context.after(() => db.end());
  const start = Date.now();
  const columns = (await db.query('SELECT * FROM subscribers')).fields.map(({ name }) => name);
  assert.deepEqual(columns, ['chat_id', 'last_sent_day', 'next_send_at_ms']);
  assert.deepEqual(await bot.getDueWarmupMessages(db, start + day), []);
  await bot.registerSubscriber(db, chatId, start);
  assert.deepEqual((await bot.getDueWarmupMessages(db, start + day)).map(item => item.day), [4]);
});

test('initBotDb rejects unscoped connections and rolls back schema errors', async (context) => {
  await assert.rejects(() => bot.initBotDb(), /disposable/);
  await assert.rejects(() => bot.initBotDb(process.env.TEST_DATABASE_URL), /Unexpected bot test schema/);
  const db = await openBot(context);
  assert.equal((await bot.getDueWarmupMessages(db)).length, 0);

  const { client, url } = await bot.createBotSchema(context);
  await client.query('CREATE VIEW subscribers AS SELECT 1 AS chat_id, 0 AS last_sent_day, 0 AS next_send_at_ms');
  await assert.rejects(() => bot.initBotDb(url), { code: '42809' });
  assert.equal((await client.query('SELECT chat_id FROM subscribers')).rows[0].chat_id, 1);
});

test('startBot handles updates, PDF sending, missing PDF fallback, warmup 403 stop, polling retries, and CLI startup error', async (context) => {
  await assert.rejects(() => bot.startBot({ token: '' }), /TELEGRAM_BOT_TOKEN/);

  const originalFetch = globalThis.fetch;
  context.after(() => {
    globalThis.fetch = originalFetch;
  });

  // Scenario A: valid PDF, update dispatch error, warmup success + 403 block, poll retry, SIGTERM inside update
  const dir = mkdtempSync(join(tmpdir(), 'olga-telegram-test-'));
  context.after(() => rmSync(dir, { recursive: true, force: true }));
  const { url: databaseUrl } = await bot.createBotSchema(context);
  const pdfPath = join(dir, 'guide.pdf');
  writeFileSync(pdfPath, '%PDF-1.4\n', 'utf8');

  const seed = await bot.initBotDb(databaseUrl);
  const past = Date.now() - 2 * day;
  await bot.registerSubscriber(seed, 1001, past);
  await bot.registerSubscriber(seed, 1002, past);
  await seed.end();

  let pollCount = 0;
  const sentMethods = [];
  globalThis.fetch = async (url, init) => {
    const method = url.split('/').pop();
    sentMethods.push(method);
    if (method === 'getUpdates') {
      pollCount += 1;
      if (pollCount === 1) {
        return {
          ok: true,
          status: 200,
          json: async () => ({
            ok: true,
            result: [
              { update_id: 1, message: { chat: { id: 2001, type: 'private' }, text: '/start' } },
              { update_id: 2, message: { chat: { id: 2002, type: 'private' }, text: '/series' } },
            ],
          }),
        };
      }
      if (pollCount === 2) {
        throw new Error('network glitch');
      }
      if (pollCount === 3) {
        return {
          ok: true,
          status: 200,
          json: async () => {
            process.emit('SIGTERM');
            return {
              ok: true,
              result: [
                { update_id: 3, message: { chat: { id: 2003, type: 'private' }, text: '/stop' } },
              ],
            };
          },
        };
      }
    }
    if (method === 'sendMessage') {
      const payload = JSON.parse(init.body);
      if (payload.chat_id === 2002) {
        return { ok: false, status: 500, json: async () => ({ ok: false }) };
      }
      if (payload.chat_id === 1002) {
        return { ok: false, status: 403, json: async () => ({ ok: false }) };
      }
    }
    return { ok: true, status: 200, json: async () => ({ ok: true, result: true }) };
  };

  await bot.startBot({ token: 'fake-token', databaseUrl, pdfPath, retryDelayMs: 5 });
  assert.ok(sentMethods.includes('sendDocument'));
  assert.ok(sentMethods.includes('sendMessage'));

  // Scenario B: missing PDF fallback, SIGINT mid-warmup, and poll error while shutting down
  const { url: secondUrl } = await bot.createBotSchema(context);
  const seed2 = await bot.initBotDb(secondUrl);
  await bot.registerSubscriber(seed2, 3001, past);
  await bot.registerSubscriber(seed2, 3002, past);
  await seed2.end();

  let warmupCount = 0;
  let pollCountB = 0;
  globalThis.fetch = async (url) => {
    const method = url.split('/').pop();
    if (method === 'getUpdates') {
      pollCountB += 1;
      if (pollCountB === 1) {
        return {
          ok: true,
          status: 200,
          json: async () => ({
            ok: true,
            result: [
              { update_id: 10, message: { chat: { id: 4001, type: 'private' }, text: '/guide' } },
            ],
          }),
        };
      }
      process.emit('SIGINT');
      throw new Error('shutdown abort');
    }
    if (method === 'sendMessage') {
      warmupCount += 1;
      if (warmupCount === 2) {
        process.emit('SIGINT');
      }
    }
    return { ok: true, status: 200, json: async () => ({ ok: true, result: true }) };
  };

  await bot.startBot({
    token: 'fake-token',
    databaseUrl: secondUrl,
    pdfPath: join(dir, 'missing.pdf'),
    retryDelayMs: 5,
  });

  // Scenario C: CLI entrypoint fails cleanly with exit code 1 when TELEGRAM_BOT_TOKEN is unset
  const cliResult = await new Promise((resolve, reject) => {
    const child = spawn(process.execPath, [fileURLToPath(new URL('./fixtures/bot.mjs', import.meta.url))], {
      env: { ...process.env, TELEGRAM_BOT_TOKEN: '' },
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    let stderr = '';
    child.stderr.on('data', (chunk) => { stderr += chunk.toString('utf8'); });
    child.on('error', reject);
    child.on('exit', (code) => resolve({ code, stderr }));
  });
  assert.equal(cliResult.code, 1);
  assert.ok(cliResult.stderr.includes('Bot startup failed'));
});
