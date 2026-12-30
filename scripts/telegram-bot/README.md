# Telegram-бот Ольги Санкара

Бот выдаёт бесплатный [PDF-гайд](http://osancara.com/#daily) и отправляет семь материалов по желанию читателя.

Рабочий бот написан на Rust и запускается службой `olga-telegram-bot.service`. Исходный код находится в `scripts/telegram-bot-rs/`.

Поддерживаемые команды (`@SankaraBot`):
- `/start` и `/guide` отправляют PDF и ссылку на введение. Напоминания подключаются отдельно.
- `/series` подключает семь сообщений. В последнем есть приглашение на курс. Между успешно отправленными сообщениями проходит не менее 24 часов, даже после перерыва в работе бота.
- `/test` отправляет прямую ссылку на интерактивный тест систем тела (`http://osancara.com/test-sistemy-tela/`).
- `/reset` очищает историю диалога с ИИ для текущего пользователя и начинает беседу заново.
- `/stop` останавливает рассылку. Повторный `/series` продолжает прерванную серию с очередного материала через сутки. Завершившаяся серия повторно не стартует.
- На вопросы в личном чате бот отвечает через OpenAI API (`OPENAI_API_KEY`, `OPENAI_MODEL=gpt-4.1-mini`). Для ответа он использует последние 8 сообщений диалога, поиск по `catalog.search_documents` и текст из `LLMS_TXT_PATH=/srv/olga/llms.txt`. Правила общения и ограничения для тем здоровья приведены в [описании авторского стиля](../../docs/OLGA_VOICE_AND_STYLE.md).

## Настройка

1. [Настройте PostgreSQL](../../README.md#postgresql-setup). После первого `npm run db:seed` выдайте роли `olga_bot` право `SELECT` на `catalog.search_documents`. В рабочей базе у этой роли порядок поиска схем `bot, catalog`.
2. Передайте службе `TELEGRAM_BOT_TOKEN` и `DATABASE_URL` для роли `olga_bot` через закрытый файл окружения вне каталога сайта с правами `0600`. При запуске бот выполняет [schema.sql](../telegram-bot-rs/schema.sql). В `bot.subscribers` он хранит идентификатор чата, номер отправленного материала и время следующего сообщения. В `bot.chat_history` сохраняется история диалогов, в `bot.bot_state` — позиция чтения обновлений Telegram.
3. Для сборки передайте через `CATALOG_DATABASE_URL` подключение к каталогу с правами чтения (`olga_mcp`). Если эта переменная не задана, сборщик проверяет по порядку `DATABASE_URL`, `TEST_DATABASE_URL` и `/etc/olga/catalog.url`. Бот получает открытые тексты разделов `bot` и `author` из `catalog.site_copy` и контакт из `catalog.site_meta.telegram_url`. После изменения этих значений пересоберите и перезапустите бота.

   ```bash
   cargo build --release --locked --manifest-path scripts/telegram-bot-rs/Cargo.toml --target-dir scripts/telegram-bot-rs/target
   ```

4. Запустите один экземпляр `scripts/telegram-bot-rs/target/release/olga-telegram-bot` через службу или вручную. В Telegram проверьте `/start`, `/series` и `/stop`. Бот читает `guides/5-ezhednevnyh-praktik.pdf`, который обновляет `npm run build:pdf`. Путь к локальному PDF можно переопределить через `GUIDE_PDF_PATH`.
5. Укажите публичный URL бота в поле `catalog.author_profile.telegram_bot_url`. Обновите поиск командой `npm run db:seed` от имени редактора. Перед выкладкой пересоберите сайт командой `npm run build` с подключением для чтения.

## Локальная проверка

[Подготовьте две локальные базы PostgreSQL](../../README.md#quick-start). Для сборки нужен заполненный каталог в `DATABASE_URL`. Для временных схем тестам нужна отдельная база в `TEST_DATABASE_URL`.

```bash
cargo test --locked --manifest-path scripts/telegram-bot-rs/Cargo.toml
node --test tests/bot.unit.test.mjs
```

Тесты имитируют доставку в Telegram. Версия на Node.js в `tests/fixtures/bot.mjs` служит для проверки совместимости.
