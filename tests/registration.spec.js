import { test, expect } from './browser-fixtures.js';

test.use({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true, serviceWorkers: 'block' });

async function openRegistration(page, context, baseURL) {
  const origin = new URL(baseURL).origin;
  const outgoing = [];
  // A page route cannot intercept the first request from a new tab.
  await context.route('**/*', route => {
    const request = route.request();
    if (new URL(request.url()).origin === origin && request.method() === 'GET') return route.fallback();
    outgoing.push(request.url());
    return route.fulfill({ contentType: 'text/html', body: '<title>Local draft preview</title>' });
  });
  await page.goto('/contact/');
  await page.locator('article a[href="/#contact"]').tap();
  await expect(page).toHaveURL('/#contact');
  const form = page.locator('#registration-form');
  await expect(form).toBeVisible();
  await expect(form).toHaveAttribute('data-clarity-mask', 'true');
  return {
    form, outgoing,
    name: form.getByLabel('Имя', { exact: true }),
    contact: form.getByLabel('Email или @имя в Telegram'),
    program: form.getByRole('combobox'),
    consent: form.getByRole('checkbox'),
    submit: form.getByRole('button', { name: 'Подготовить запись' }),
    draft: form.locator('#registration-open-draft'),
  };
}

test('mobile registration validates fields and revoking consent invalidates a prepared draft', async ({ page, context, baseURL }) => {
  const { form, name, contact, program, consent, submit, draft, outgoing } = await openRegistration(page, context, baseURL);
  await submit.tap();
  await expect(name).toBeFocused();
  await expect(name).toHaveAccessibleDescription('Укажите имя.');
  await expect(form.locator('[aria-invalid="true"]')).toHaveCount(4);
  await name.fill('Анна');
  await contact.fill('invalid');
  await program.selectOption('body-course');
  await submit.tap();
  await expect(contact).toBeFocused();
  await expect(contact).toHaveAccessibleDescription(/Укажите email/);
  await contact.fill('@anna_test');
  await submit.tap();
  await expect(consent).toBeFocused();
  await expect(draft).toBeHidden();
  await consent.check();
  await submit.tap();
  await expect(draft).toBeFocused();
  await expect(form.getByRole('status')).toContainText('Черновик готов');
  await consent.uncheck();
  await expect(draft).toBeHidden();
  await expect(draft).toBeDisabled();
  await expect(form.getByRole('status')).toBeEmpty();
  expect(outgoing).toEqual([]);
});

test('opens a correctly encoded Telegram draft only on explicit request', async ({ page, context, baseURL }) => {
  const { form, name, contact, program, consent, submit, draft, outgoing } = await openRegistration(page, context, baseURL);
  const message = 'Запись & время?\n+ детали #1';
  await name.fill('  Анна  ');
  await contact.fill('anna+test@example.invalid');
  await program.selectOption('body-course');
  await form.getByLabel('Сообщение Ольге').fill(message);
  await consent.check();
  await submit.tap();
  await expect(draft).toBeEnabled();
  await expect(page).toHaveURL('/#contact');
  await expect(page.locator('a[href*="example.invalid"]')).toHaveCount(0);
  expect(outgoing).toEqual([]);

  const [popup] = await Promise.all([context.waitForEvent('page'), draft.tap()]);
  await expect(popup).toHaveTitle('Local draft preview');
  expect(outgoing).toEqual([popup.url()]);
  const url = new URL(popup.url());
  expect(url.origin + url.pathname).toBe('https://t.me/OljCancara');
  expect([...url.searchParams]).toEqual([['text', [
    'Здравствуйте, Ольга!', '',
    `Я хочу узнать об участии в программе «${await program.locator('option:checked').innerText()}».`,
    'Имя: Анна', 'Контакт для ответа: anna+test@example.invalid', '', message,
  ].join('\n')]]);
  expect(await popup.evaluate(() => [window.opener, document.referrer])).toEqual([null, '']);
  await expect(page).toHaveURL('/#contact');
});
