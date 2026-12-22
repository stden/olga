// Test-only reference for migration and delivery behavior. The deployed bot is scripts/telegram-bot-rs.
import { existsSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import pg from 'pg';
import { createTestSchema } from './pg.mjs';

const ROOT = resolve(import.meta.dirname, '../..');
const GUIDE_FILENAME = '5-ezhednevnyh-praktik.pdf';
const DEFAULT_PDF_PATH = resolve(ROOT, 'scripts', 'telegram-bot', GUIDE_FILENAME);
const DAY_MS = 24 * 60 * 60 * 1000;
const FLUSH_INTERVAL_MS = 15 * 60 * 1000;
const MAX_UPDATES = 100;
const LAST_DAY = 7;

export async function createBotSchema(t) {
  const db = await createTestSchema(t);
  await db.client.query(`
    CREATE TABLE site_copy (section TEXT, key TEXT, value TEXT NOT NULL, PRIMARY KEY (section, key));
    INSERT INTO site_copy
      SELECT 'bot', 'WARMUP_' || day, 'Practice ' || day FROM generate_series(1, 7) AS day;
    INSERT INTO site_copy
      SELECT 'bot', key, lower(key) FROM unnest(ARRAY[
        'GUIDE_CAPTION', 'PDF_MISSING_REPLY', 'STOP_REPLY', 'SERIES_STARTED', 'SERIES_ACTIVE', 'SERIES_COMPLETED'
      ]) AS key;
  `);
  return db;
}

export async function initBotDb(databaseUrl) {
  if (!databaseUrl) throw new Error('A disposable bot test schema is required');
  const db = new pg.Client({ connectionString: databaseUrl });
  await db.connect();
  try {
    const { rows: [scope] } = await db.query('SELECT current_schema() AS name');
    if (!/^olga_test_[a-f0-9]{32}$/.test(scope.name)) throw new Error('Unexpected bot test schema');
    await db.query('BEGIN');
    const columns = await db.query(`
      SELECT column_name FROM information_schema.columns
      WHERE table_schema = current_schema() AND table_name = 'subscribers'
    `);
    const isLegacy = columns.rows.some(({ column_name }) => column_name === 'first_name');
    if (isLegacy) await db.query('ALTER TABLE subscribers RENAME TO legacy_subscribers');

    await db.query(`
      CREATE TABLE IF NOT EXISTS subscribers (
        chat_id BIGINT PRIMARY KEY,
        last_sent_day BIGINT NOT NULL DEFAULT 0 CHECK (last_sent_day BETWEEN 0 AND 7),
        next_send_at_ms BIGINT
      )
    `);
    if (isLegacy) {
      // A guide request was not consent to subscribe. Keep progress but wait for /series.
      await db.query(`
        INSERT INTO subscribers (chat_id, last_sent_day)
          SELECT chat_id, GREATEST(0, LEAST(last_sent_day, $1)) FROM legacy_subscribers
      `, [LAST_DAY]);
      await db.query('DROP TABLE legacy_subscribers');
    }

    await db.query('CREATE INDEX IF NOT EXISTS idx_subscribers_next ON subscribers (next_send_at_ms)');
    await db.query('COMMIT');
    return db;
  } catch (error) {
    await db.end(); // Disconnect rolls back the migration, including any DDL.
    throw error;
  }
}

export async function registerSubscriber(db, chatId, nowMs = Date.now()) {
  const change = await db.query(`
    INSERT INTO subscribers (chat_id, next_send_at_ms)
    VALUES ($1, $2)
    ON CONFLICT(chat_id) DO UPDATE SET next_send_at_ms = excluded.next_send_at_ms
    WHERE subscribers.next_send_at_ms IS NULL AND subscribers.last_sent_day < $3
  `, [chatId, nowMs + DAY_MS, LAST_DAY]);

  if (change.rowCount) return 'started';
  const { rows: [subscriber] } = await db.query('SELECT last_sent_day FROM subscribers WHERE chat_id = $1', [chatId]);
  return Number(subscriber.last_sent_day) === LAST_DAY ? 'completed' : 'active';
}

export async function stopSubscriber(db, chatId) {
  await db.query('UPDATE subscribers SET next_send_at_ms = NULL WHERE chat_id = $1', [chatId]);
}

export async function markStepSent(db, chatId, day, nowMs = Date.now()) {
  await db.query(`
    UPDATE subscribers
    SET last_sent_day = $1, next_send_at_ms = $2
    WHERE chat_id = $3 AND next_send_at_ms IS NOT NULL AND last_sent_day = $4
  `, [day, day === LAST_DAY ? null : nowMs + DAY_MS, chatId, day - 1]);
}

export async function getDueWarmupMessages(db, nowMs = Date.now()) {
  const { rows } = await db.query(`
    SELECT chat_id, last_sent_day, value AS text
    FROM subscribers
    JOIN site_copy ON section = 'bot' AND key = 'WARMUP_' || (last_sent_day + 1)
    WHERE next_send_at_ms <= $1 AND last_sent_day < $2
    ORDER BY next_send_at_ms, chat_id
  `, [nowMs, LAST_DAY]);

  return rows.map(({ chat_id, last_sent_day, text }) => ({
    chatId: Number(chat_id),
    day: Number(last_sent_day) + 1,
    text,
  }));
}

async function reply(db, key) {
  const { rows: [row] } = await db.query("SELECT value FROM site_copy WHERE section = 'bot' AND key = $1", [key]);
  return row.value;
}

export async function handleMessage(db, message, { sendGuide, sendText }, nowMs = Date.now()) {
  if (message?.chat?.type !== 'private' || !Number.isSafeInteger(message.chat.id)) return;
  const chatId = message.chat.id;
  const command = (message.text ?? '').trim().split(/[\s@]/, 1)[0];

  switch (command) {
    case '/start':
    case '/guide':
      await sendGuide(chatId);
      break;
    case '/series': {
      const status = await registerSubscriber(db, chatId, nowMs);
      await sendText(chatId, await reply(db, 'SERIES_' + status.toUpperCase()));
      break;
    }
    case '/stop':
      await stopSubscriber(db, chatId);
      await sendText(chatId, await reply(db, 'STOP_REPLY'));
      break;
    default:
      break;
  }
}

async function telegramApi(token, method, body, isFormData = false) {
  const response = await fetch(`https://api.telegram.org/bot${token}/${method}`, {
    method: 'POST',
    headers: isFormData ? undefined : { 'Content-Type': 'application/json' },
    body: isFormData ? body : JSON.stringify(body),
    signal: AbortSignal.timeout(40_000),
  });
  const data = await response.json();
  if (!response.ok || !data.ok) {
    const error = new Error(`Telegram ${method} failed (HTTP ${response.status})`);
    error.status = response.status;
    throw error;
  }
  return data.result;
}

async function sendPdfGuide(db, token, chatId, pdfPath, sendText) {
  if (!existsSync(pdfPath)) {
    await sendText(chatId, await reply(db, 'PDF_MISSING_REPLY'));
    return;
  }

  const form = new FormData();
  form.set('chat_id', String(chatId));
  form.set('caption', await reply(db, 'GUIDE_CAPTION'));
  form.set('document', new Blob([readFileSync(pdfPath)], { type: 'application/pdf' }), GUIDE_FILENAME);
  await telegramApi(token, 'sendDocument', form, true);
}

export async function startBot({
  token = process.env.TELEGRAM_BOT_TOKEN,
  databaseUrl,
  pdfPath = process.env.GUIDE_PDF_PATH ?? DEFAULT_PDF_PATH,
  retryDelayMs = 3000,
} = {}) {
  if (!token) throw new Error('TELEGRAM_BOT_TOKEN environment variable is required');

  const db = await initBotDb(databaseUrl);
  let offset = 0;
  let running = true;
  let nextFlushAt = 0;
  const shutdown = () => { running = false; };
  const sendText = (chatId, text) => telegramApi(token, 'sendMessage', {
    chat_id: chatId,
    text,
    link_preview_options: { is_disabled: true },
  });
  const delivery = {
    sendGuide: (chatId) => sendPdfGuide(db, token, chatId, pdfPath, sendText),
    sendText,
  };
  process.on('SIGINT', shutdown);
  process.on('SIGTERM', shutdown);

  try {
    while (running) {
      try {
        const updates = await telegramApi(token, 'getUpdates', {
          offset,
          timeout: 25,
          limit: MAX_UPDATES,
          allowed_updates: ['message'],
        });
        for (const update of updates) {
          if (!running) break;
          offset = update.update_id + 1;
          try {
            await handleMessage(db, update.message, delivery);
          } catch {
            console.error('Failed to process a Telegram command.');
          }
        }

        // Process any queued /stop commands before sending scheduled messages.
        if (running && updates.length < MAX_UPDATES && Date.now() >= nextFlushAt) {
          for (const item of await getDueWarmupMessages(db)) {
            if (!running) break;
            try {
              await sendText(item.chatId, item.text);
              await markStepSent(db, item.chatId, item.day);
            } catch (error) {
              if (error.status === 403) await stopSubscriber(db, item.chatId);
              console.error(`Failed to deliver day ${item.day} of the series.`);
            }
          }
          nextFlushAt = Date.now() + FLUSH_INTERVAL_MS;
        }
      } catch {
        if (!running) break;
        console.error('Telegram polling failed. Retrying shortly.');
        await new Promise((resolve) => setTimeout(resolve, retryDelayMs));
      }
    }
  } finally {
    process.off('SIGINT', shutdown);
    process.off('SIGTERM', shutdown);
    await db.end();
  }
}

const isMain = process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href;
if (isMain) {
  startBot().catch(() => {
    console.error('Bot startup failed. Check the Telegram token and PostgreSQL test schema.');
    process.exitCode = 1;
  });
}
