import assert from 'node:assert/strict';
import { test } from 'node:test';
import { Script } from 'node:vm';
import { renderClient } from '../mcp-server/client.mjs';
import { loadSiteContentFromDb } from '../mcp-server/db.mjs';

const content = await loadSiteContentFromDb();

test('browser quiz uses shared PostgreSQL weights, destinations and editable questions', () => {
  const { quiz, copy } = content;
  const js = renderClient(content)['tools.js'];
  const questions = JSON.parse(js.match(/const QUIZ_QUESTIONS = ([\s\S]*?);\n/)[1]);
  const results = JSON.parse(js.match(/const QUIZ_RESULTS = ([\s\S]*?);\n/)[1]);
  assert.deepEqual(questions.map((q) => q.options.map((o) => o.weights)), quiz.questionWeights);
  assert.equal(questions[0].prompt, copy.client.question1Prompt);
  assert.deepEqual(Object.keys(results), quiz.systemOrder);
  for (const [key, result] of Object.entries(results)) {
    const system = quiz.systems[key];
    assert.equal(result.label, system.label);
    assert.deepEqual(result.links.map((link) => link.href), [system.lessonUrl, system.initUrl, system.practiceUrl]);
  }
});

test('public contact data and quotes in copy remain literal in generated JavaScript', () => {
  const site = globalThis.structuredClone(content);
  const title = 'A "quote" and \'apostrophe\' ` ${missing()} \\ \n {{notAnotherVariable}}';
  site.catalog.courses.find((item) => item.slug === 'cherez-telo').title = title;
  site.catalog.contact.telegramUrl = 'https://t.me/Example_Name?ref=site';
  site.copy.client.shown = title;
  site.copy.client.timerTitle = title;
  const scripts = renderClient(site);
  const window = {};
  new Script(scripts['contact-config.js']).runInNewContext({ window });
  assert.equal(window.olgaContactConfig.telegramUsername, 'Example_Name');
  assert.equal(window.olgaContactConfig.programs[0].title, title);
  const sentence = scripts['app.js'].match(/countEl.textContent = (.*);/)[1];
  const output = new Script(sentence).runInNewContext({
    topicPrefix: '', visibleCount: 1, cardEntries: [0], pluralizeSections: () => '',
  });
  assert.ok(output.startsWith(title));
  const timer = scripts['tools.js'].match(/const title = el\('h2', null, (.*)\);/)[1];
  assert.equal(new Script(timer).runInNewContext(), title);
});

test('incomplete text and invalid public destinations stop the build', () => {
  const site = globalThis.structuredClone(content);
  site.catalog.contact.telegramUrl = 'https://example.org/Example_Name';
  assert.throws(() => renderClient(site), /Invalid public Telegram URL/);
  site.catalog.contact = content.catalog.contact;
  site.quiz.systems[site.quiz.systemOrder[0]].lessonUrl = '//example.org/';
  assert.throws(() => renderClient(site), /Invalid quiz URL/);
  site.quiz = content.quiz;
  site.catalog.courses = [];
  assert.throws(() => renderClient(site), /Missing client text: bodyCourse/);
  site.catalog.courses = content.catalog.courses;
  delete site.copy.client.question1Prompt;
  assert.throws(() => renderClient(site), /Missing client text: question1Prompt/);
});
