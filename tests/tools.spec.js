import { test, expect } from './browser-fixtures.js';

test.use({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true });

test('a paused 4-7-8 cycle resumes at the same second and stops on a mode change', async ({ page }) => {
  await page.clock.install({ time: new Date('2026-01-01T10:00:00Z') });
  await page.goto('/practices/');
  const timer = page.locator('#breath-timer');
  await timer.scrollIntoViewIfNeeded();
  const button = (name) => timer.getByRole('button', { name, exact: true });
  const phase = timer.getByRole('heading', { level: 3 });
  await button('4-7-8').tap();
  await page.clock.pauseAt(new Date('2026-01-01T10:01:00Z'));
  await button('Старт').tap();
  await page.clock.runFor(4000);
  await expect(phase).toContainText('Мягкая задержка дыхания');
  await expect(timer).toContainText('Осталось: 7 сек.');

  await page.clock.runFor(2000);
  await button('Пауза').tap();
  await page.clock.runFor(19000);
  await expect(timer).toContainText('Осталось: 5 сек.');
  await button('Старт').tap();
  await page.clock.runFor(5000);
  await expect(phase).toContainText('Плавный длинный выдох');
  await expect(timer).toContainText('Осталось: 8 сек.');
  await page.clock.runFor(8000);
  await expect(phase).toContainText('Спокойный вдох носом');
  await expect(timer).toContainText('Завершено полных циклов: 1');

  await button('4-4-4-4').tap();
  await page.clock.runFor(5000);
  await expect(button('Старт')).toBeVisible();
  await expect(phase).toContainText('Ровный вдох');
  await expect(timer).toContainText('Завершено полных циклов: 0');
});

test('changing one quiz answer updates the ranking and the linked practice on mobile', async ({ page }) => {
  await page.goto('/start/');
  const quiz = page.locator('#body-quiz');
  await quiz.scrollIntoViewIfNeeded();
  const answer = (name) => quiz.getByRole('button', { name });
  const result = quiz.locator('[aria-live="polite"]');
  for (const option of ['Тяжесть по утрам', 'Спад тонуса', 'Спина, суставы', 'Освободить фасции', 'Стакан тёплой воды']) {
    await answer(option).tap();
  }
  await expect(result).toContainText('Отвечено: 5 из 6');
  await expect(result.getByRole('link')).toHaveCount(0);

  const support = answer('Чувство надёжной опоры');
  const warmth = answer('Тепло в груди, открытое дыхание');
  await support.tap();
  await expect(result.getByRole('heading')).toContainText('Костная система');
  await expect(result.getByRole('listitem').first()).toContainText('10 б.');
  await warmth.tap();
  await expect(support).toHaveAttribute('aria-pressed', 'false');
  await expect(warmth).toHaveAttribute('aria-pressed', 'true');
  await expect(result.getByRole('heading')).toContainText('Гормональный фон');
  await expect(result.getByRole('listitem').first()).toContainText('9 б.');
  await result.getByRole('link', { name: /Вода и лимфа/ }).tap();
  await expect(page).toHaveURL('/practices/teplaya-voda-i-limfa/');
  await expect(page.getByRole('heading', { level: 1 })).toContainText('стаканом воды');
});
