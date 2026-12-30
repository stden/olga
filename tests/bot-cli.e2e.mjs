import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { once } from 'node:events';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { createTestSchema } from './fixtures/pg.mjs';

test('the compiled bot sends its question and course context, then prints the API reply', async (t) => {
  const question = 'Где найти ежедневные практики?';
  const reply = 'Материалы курса и ежедневные практики доступны на http://osancara.com/practices/.';
  const requests = [];
  const server = createServer(async (req, res) => {
    const chunks = [];
    for await (const chunk of req) chunks.push(chunk);
    requests.push({
      method: req.method, path: req.url, auth: req.headers.authorization,
      body: JSON.parse(Buffer.concat(chunks).toString('utf8')),
    });
    res.writeHead(200, { 'Content-Type': 'application/json' });
    res.end(JSON.stringify({ choices: [{ message: { role: 'assistant', content: reply } }] }));
  });
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  t.after(() => new Promise(resolve => server.close(resolve)));

  const { client, url } = await createTestSchema(t);
  await client.query(readFileSync(new URL('../data/catalog.sql', import.meta.url), 'utf8'));
  await client.query(`
    INSERT INTO search_documents (doc_id, id, kind, title, subtitle, text, url, search_blob, title_blob, metadata)
    VALUES (1, 'sample', 'practice', 'Практики', '', 'PostgreSQL test excerpt',
            'http://osancara.com/practices/', 'ежедневные практики', 'практики', '{}')
  `);
  const { stdout } = await promisify(execFile)(process.env.OLGA_TEST_BOT_BIN, ['--ask', question], {
    timeout: 30000,
    env: {
      OPENAI_BASE_URL: `http://127.0.0.1:${server.address().port}/v1`,
      OPENAI_API_KEY: 'test-key',
      OPENAI_MODEL: 'test-model',
      LLMS_TXT_PATH: fileURLToPath(new URL('../llms.txt', import.meta.url)),
      DATABASE_URL: url,
    },
  });
  assert.equal(requests.length, 1);
  const [request] = requests;
  assert.equal(request.method, 'POST');
  assert.equal(request.path, '/v1/chat/completions');
  assert.equal(request.auth, 'Bearer test-key');
  assert.equal(request.body.model, 'test-model');
  assert.deepEqual(request.body.messages.at(-1), { role: 'user', content: question });
  assert.equal(request.body.messages[0].role, 'system');
  assert.match(request.body.messages[0].content, /http:\/\/osancara\.com\/lessons\//);
  assert.match(request.body.messages[0].content, /^- Практики \(http:\/\/osancara\.com\/practices\/\): PostgreSQL test excerpt$/m);
  assert.equal(stdout.trim(), reply);
});
