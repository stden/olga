import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { Script } from 'node:vm';

function browserScript(file) {
  const url = new URL(file, import.meta.url);
  return new Script(readFileSync(url, 'utf8'), { filename: url.href });
}

const configScript = browserScript('../contact-config.js');
const registration = browserScript('../registration.js');

// Each page gets its own JS globals. Capture outgoing clicks without navigating.
function page(overrides = {}) {
  const window = {};
  configScript.runInNewContext({ window });
  window.olgaContactConfig = overrides === null ? null : { ...window.olgaContactConfig, ...overrides };

  const opened = [];
  const created = [];
  const telegram = {};
  const email = { hidden: true };
  const socials = {
    children: [],
    append(link) { this.children.push(link); },
    get childElementCount() { return this.children.length; },
  };
  const links = {
    'a[data-contact-telegram]': [telegram],
    'a[data-contact-email]': [email],
    '[data-contact-socials]': [socials],
  };
  const elements = {};
  const document = {
    getElementById: (id) => elements[id],
    querySelectorAll: (selector) => links[selector] ?? [],
    createElement() {
      const link = { click() { opened.push(this); } };
      created.push(link);
      return link;
    },
  };
  function field(key, maxLength) {
    const id = 'registration-' + key;
    const attrs = new Map([['aria-describedby', id + '-error']]);
    const error = { hidden: true };
    elements[id + '-error'] = error;
    elements[id] = {
      value: '', maxLength, disabled: true, error,
      getAttribute: (name) => attrs.get(name),
      setAttribute: (name, value) => attrs.set(name, value),
      removeAttribute: (name) => attrs.delete(name),
      focus() { document.activeElement = this; },
    };
    return elements[id];
  }
  const name = field('name', 80);
  const contact = field('contact', 120);
  const message = field('message', 500);
  const consent = field('consent');
  const website = field('website');
  const program = field('program');
  program.options = [];
  program.add = (option) => program.options.push(option);
  function Option(text, value) { return { text, value }; }

  const status = elements['registration-status'] = {
    dataset: {},
    removeAttribute(attr) { if (attr === 'data-state') delete this.dataset.state; },
  };
  const draft = elements['registration-open-draft'] = {
    hidden: true, disabled: true,
    addEventListener(type, fn) { this[type] = fn; },
    focus() { document.activeElement = this; },
  };
  const form = elements['registration-form'] = {
    hidden: true,
    querySelector: (selector) => elements[selector.slice(1)],
    querySelectorAll: () => [name, contact, program, message, consent, website],
    addEventListener(type, fn) { this[type] = fn; },
  };
  registration.runInNewContext({ window, document, URL, Option });
  function submit() {
    const event = new Event('submit', { cancelable: true });
    form.submit(event);
    assert.ok(event.defaultPrevented);
  }
  return { document, form, name, contact, program, message, consent, website, status, draft, submit,
    opened, created, telegram, email, socials };
}

function filledForm() {
  const p = page();
  p.name.value = '  Анна  ';
  p.contact.value = ' @anna_1 ';
  p.program.value = 'body-course';
  p.consent.checked = true;
  return p;
}

test('registration prepares a private draft and opens Telegram only on explicit click', () => {
  const p = filledForm();
  assert.equal(p.form.hidden, false);
  assert.equal(p.contact.disabled, false);
  assert.equal(p.program.options[0].value, 'body-course');
  assert.equal(p.email.hidden, true);
  assert.equal(p.socials.hidden, true);
  p.message.value = '  Дни & время?\n+ детали #1  ';
  p.submit();
  assert.equal(p.status.dataset.state, 'success');
  assert.equal(p.draft.hidden, false);
  assert.equal(p.draft.disabled, false);
  assert.equal(p.document.activeElement, p.draft);
  assert.equal(p.telegram.href, 'https://t.me/OljCancara');
  assert.equal(p.created.length, 0);
  assert.equal(p.opened.length, 0);

  p.draft.click();
  assert.equal(p.opened.length, 1);
  const [link] = p.opened;
  const url = new URL(link.href);
  assert.equal(url.origin + url.pathname, p.telegram.href);
  assert.equal(link.target, '_blank');
  assert.equal(link.rel, 'noopener noreferrer');
  assert.deepEqual([...url.searchParams], [['text', [
    'Здравствуйте, Ольга!', '',
    `Я хочу узнать об участии в программе «${p.program.options[0].text}».`,
    'Имя: Анна', 'Контакт для ответа: @anna_1', '', 'Дни & время?', '+ детали #1',
  ].join('\n')]]);
});

test('withdrawing consent clears the draft until consent is restored and the form resubmitted', () => {
  const p = filledForm();
  p.submit();
  p.consent.checked = false;
  p.form.input({ target: p.consent });
  assert.equal(p.status.dataset.state, undefined);
  assert.equal(p.draft.hidden, true);
  assert.equal(p.draft.disabled, true);
  p.draft.click();
  assert.equal(p.opened.length, 0);
  p.submit();
  assert.equal(p.document.activeElement, p.consent);
  assert.equal(p.consent.error.hidden, false);
  p.consent.checked = true;
  p.contact.value = 'anna+body@example.org';
  p.submit();
  p.draft.click();
  const text = new URL(p.opened[0].href).searchParams.get('text');
  assert.ok(text.endsWith('Контакт для ответа: anna+body@example.org'));
  assert.ok(!text.includes('@anna_1'));
});

test('invalid fields show accessible warnings and editing clears only the corrected field', () => {
  const p = filledForm();
  p.name.value = '123';
  p.contact.value = '@bad name';
  p.program.value = 'unknown';
  p.message.value = 'а'.repeat(501);
  p.submit();
  assert.equal(p.document.activeElement, p.name);
  assert.equal(p.draft.hidden, true);
  for (const field of [p.name, p.contact, p.program, p.message]) {
    assert.equal(field.getAttribute('aria-invalid'), 'true');
    assert.equal(field.error.hidden, false);
    assert.ok(field.error.textContent);
  }
  p.name.value = 'Анна';
  p.form.input({ target: p.name });
  assert.equal(p.name.error.hidden, true);
  assert.equal(p.name.getAttribute('aria-invalid'), undefined);
  assert.equal(p.contact.error.hidden, false);
});

test('the honeypot prevents opening a previously prepared draft', () => {
  const p = filledForm();
  p.submit();
  p.website.value = 'https://example.org';
  p.form.input({ target: p.website });
  p.submit();
  assert.equal(p.status.dataset.state, 'error');
  assert.equal(p.draft.hidden, true);
  p.draft.click();
  assert.equal(p.opened.length, 0);
});

test('registration accepts exact field limits and rejects overflow even with valid contact syntax', () => {
  const p = filledForm();
  p.name.value = 'И'.repeat(80);
  p.contact.value = 'a'.repeat(55) + '@' + 'b'.repeat(60) + '.org';
  p.message.value = 'б'.repeat(500);
  p.submit();
  assert.equal(p.draft.disabled, false);

  p.name.value += 'И';
  p.contact.value = 'b' + p.contact.value;
  p.submit();
  assert.equal(p.draft.disabled, true);
  assert.equal(p.name.error.hidden, false);
  assert.equal(p.contact.error.hidden, false);
  assert.equal(p.message.error.hidden, true);
});

test('registration stays disabled without configuration, a valid Telegram name or programs', () => {
  for (const config of [null, { telegramUsername: '' }, { telegramUsername: '../invalid' }]) {
    const p = page(config);
    assert.equal(p.form.hidden, true);
    assert.equal(p.name.disabled, true);
    assert.equal(p.telegram.href, undefined);
  }
  const p = page({ programs: [], email: 'bad email' });
  assert.equal(p.form.hidden, true);
  assert.equal(p.email.hidden, true);
  assert.equal(p.telegram.href, 'https://t.me/OljCancara');
});

test('contact links encode email and accept only labelled HTTPS social URLs without credentials', () => {
  const p = page({
    email: 'anna+body@example.org',
    socialLinks: [
      { url: 'bad URL', label: 'Invalid' },
      { url: 'http://example.org', label: 'HTTP' },
      { url: 'https://user@example.org', label: 'User' },
      { url: 'https://:password@example.org', label: 'Password' },
      { url: 'https://example.org' },
      { url: 'https://example.org/hello', label: 'Hello' },
    ],
  });
  assert.equal(p.email.href, 'mailto:anna%2Bbody@example.org');
  assert.equal(p.email.hidden, false);
  assert.equal(p.socials.hidden, false);
  assert.equal(p.socials.children.length, 1);
  const [link] = p.socials.children;
  assert.equal(link.href, 'https://example.org/hello');
  assert.equal(link.textContent, 'Hello');
  assert.equal(link.target, '_blank');
  assert.equal(link.rel, 'noopener noreferrer');
});
