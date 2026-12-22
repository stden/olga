import { readFileSync } from 'node:fs';

const files = [
  'app.js', 'tools.js', 'registration.js', 'contact-config.js',
  'scripts/lazy-media.js', 'scripts/section-meta.js',
];

function required(text, key) {
  if (typeof text !== 'string' || !text.trim()) throw new Error(`Missing client text: ${key}`);
  return text;
}

// The interactive quiz and the server-rendered recommendations use the same
// weights, order, system names and destinations. Some button captions are longer.
function quizData({ questionWeights, systemOrder, systems }, copy) {
  const text = (key) => required(copy[key], key);
  const questions = questionWeights.map((options, i) => ({
    prompt: text(`question${i + 1}Prompt`),
    options: options.map((weights, j) => ({
      label: text(`question${i + 1}Answer${j + 1}`),
      weights,
    })),
  }));
  const results = Object.fromEntries(systemOrder.map((key) => {
    const system = systems[key];
    const links = ['lesson', 'init', 'practice'].map((type) => {
      const href = system[type + 'Url'];
      if (!/^\/(?:[a-z0-9-]+\/)+$/.test(href)) throw new Error(`Invalid quiz URL: ${key}.${type}`);
      const caption = key + type[0].toUpperCase() + type.slice(1) + 'Label';
      return { href, label: required(copy[caption] ?? system[type + 'Label'], caption) };
    });
    return [key, {
      label: required(system.label, key),
      title: text(key + 'Title'),
      summary: text(key + 'Summary'),
      links,
    }];
  }));
  return { questions, systemOrder, results };
}

// Plain placeholders are inside JS strings. Escape delimiters for single,
// double and backtick quotes, including interpolation in template literals.
function stringContent(value) {
  return JSON.stringify(value).slice(1, -1).replace(/['`]|\$\{/g, '\\$&');
}

export function renderClient({ catalog, copy, quiz, publicContacts }) {
  const telegram = /^https:\/\/t\.me\/([a-z0-9_]{1,32})(?:[?#].*)?$/i.exec(catalog.contact.telegramUrl);
  if (!telegram) throw new Error('Invalid public Telegram URL');
  const strings = {
    ...copy.client,
    telegramUsername: telegram[1],
    bodyCourse: catalog.courses.find((course) => course.slug === 'cherez-telo')?.title,
  };
  const data = {
    ...quizData(quiz, strings),
    email: publicContacts.email,
    socialLinks: publicContacts.socialLinks.map(({ label, url }) => ({ label, url })),
  };
  return Object.fromEntries(files.map((file) => {
    const url = new URL(`../scripts/build/templates/client/${file}.tpl`, import.meta.url);
    const template = readFileSync(url, 'utf8');
    // Structured quiz and contact values occupy whole JS expressions.
    const source = template.replace(/\{\{(@?)(\w+)\}\}/g, (_, structured, key) => structured
      ? JSON.stringify(data[key], null, 2).replaceAll('\n', '\n  ')
      : stringContent(required(strings[key], key)));
    return [file, source];
  }));
}
