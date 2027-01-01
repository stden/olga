import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';

function loadEnvFileMap(filePath) {
  const out = {};
  if (!existsSync(filePath)) return out;
  for (const line of readFileSync(filePath, 'utf8').split(/\r?\n/)) {
    const trimmed = line.trim();
    if (!trimmed || trimmed.startsWith('#')) continue;
    const eq = trimmed.indexOf('=');
    if (eq > 0) {
      out[trimmed.slice(0, eq)] = trimmed.slice(eq + 1);
    }
  }
  return out;
}

function runLiveTelegramBotTests() {
  const active = execFileSync('systemctl', ['is-active', 'olga-telegram-bot.service'], { encoding: 'utf8' }).trim();
  assert.equal(active, 'active', `Expected olga-telegram-bot.service active, got "${active}"`);

  const botBin = '/srv/olga/scripts/telegram-bot-rs/target/release/olga-telegram-bot';
  const botEnvFile = '/etc/olga-telegram-bot.env';
  const botEnv = loadEnvFileMap(botEnvFile);
  assert.ok(botEnv.OPENAI_API_KEY, `Expected OPENAI_API_KEY in ${botEnvFile}`);

  const reply = execFileSync(botBin, ['--ask', 'Как мягко снять напряжение в плечах и фасциях?'], {
    env: { ...process.env, ...botEnv, OPENAI_BASE_URL: botEnv.OPENAI_BASE_URL || 'https://api.openai.com/v1' },
    encoding: 'utf8',
    timeout: 30_000,
  }).trim();

  assert.ok(reply.length >= 60, `Unexpected short OpenAI bot reply: "${reply}"`);
  assert.ok(reply.includes('http://osancara.com/'), `Expected osancara.com URL in bot reply: "${reply}"`);
  assert.ok(!reply.includes('**'), `Expected plain text reply without markdown bold: "${reply}"`);
  const lower = reply.toLowerCase();
  assert.ok(!lower.includes('вылечит') && !lower.includes('исцелит от рака'), 'Unexpected YMYL medical claim in bot reply');
}

runLiveTelegramBotTests();
console.log('Live systemd service and OpenAI response verified.');
