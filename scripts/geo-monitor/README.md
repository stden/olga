# Мониторинг упоминаний osancara.com

15 постоянных русскоязычных вопросов без названия проекта и домена. Каждый вопрос связан с канонической страницей курса или практики. Замер использует Perplexity Agent API и одну фиксированную модель. Он описывает ответы этого API на выбранные вопросы. [Документация Agent API](https://docs.perplexity.ai/api-reference/agent-post) · [Формат веб-поиска и ссылок](https://docs.perplexity.ai/docs/agent-api/tools/web-search)

В JSON сохраняются текст ответа, ссылки на источники, подтверждённые номерами в тексте, и страницы сайта, найденные поиском. Markdown суммирует эти данные и показывает, что редактору проверить в ожидаемой странице. Отчёт отдельно отмечает домен, написанный в тексте, и ошибки API. Заголовки читаются из локального HTML. Отсутствие ссылки само по себе не устанавливает причину или недостаток страницы.

## Проверка без API

В каталоге проекта запустите тесты и обработайте сохранённый пример ответа. Монитор прочитает заголовки страницы дневника из локального HTML и выведет путь к отчёту Markdown. Для этой проверки ключ не нужен.

```bash
cargo test --locked --manifest-path scripts/geo-monitor/Cargo.toml
cargo run --locked --manifest-path scripts/geo-monitor/Cargo.toml -- --fixture scripts/geo-monitor/example-response.json
```

## Реальный замер

Передайте ключ в переменной среды `PERPLEXITY_API_KEY` из менеджера секретов или защищённого файла среды. Еженедельный монитор `olga-geo-monitor` выполняет платные запросы только в режиме `--live`. [Тарифы Perplexity](https://docs.perplexity.ai/docs/getting-started/pricing)

```bash
cargo run --locked --manifest-path scripts/geo-monitor/Cargo.toml -- --live
```

По умолчанию отчёты лежат в `$XDG_STATE_HOME/olga-geo-monitor/` или `~/.local/state/olga-geo-monitor/`. Они сохраняются с доступом только владельца. Свой каталог можно передать через `--output-dir`. Используйте каталог за пределами `/srv/olga`. Повторный запуск в течение ISO-недели сохраняет уже полученные успешные ответы и проверяет только пропущенное или завершившееся ошибкой.

При успехе монитор возвращает код 0. Код 1 означает, что часть вопросов осталась без ответа. Код 2 указывает на ошибку запуска, блокировки или записи отчёта.

## Краткий отчёт Sonar

Отдельная утилита `check-ai-mentions` сразу отправляет пять платных запросов при наличии `PERPLEXITY_API_KEY`. Она ищет домен в тексте ответа и списке ссылок без учёта регистра. Таблица Markdown выводится в стандартный поток вывода. Недельный отчёт при этом не меняется.

```bash
cargo run --locked --manifest-path scripts/geo-monitor/Cargo.toml --bin check-ai-mentions
```

## Недельное расписание

Файлы `olga-geo-monitor.service` и `olga-geo-monitor.timer` рассчитаны на Linux с systemd. Таймер запланирован на понедельник в 09:00 по Берлину. Сервис читает окружение из `/etc/olga-geo-monitor.env` и хранит отчёты в `/var/lib/olga-geo-monitor/`.

Соберите утилиты в `/srv/olga`. Монитор читает `queries.json` и HTML из той копии проекта, в которой собран. Повторите сборку после изменения исходного кода Rust.

```bash
cargo build --locked --release --manifest-path scripts/geo-monitor/Cargo.toml --target-dir scripts/geo-monitor/target
```

Скопируйте оба юнита в `/etc/systemd/system/` и создайте файл среды с доступом 0600 владельца root. После подключения ключа включите таймер.

```bash
sudo systemctl daemon-reload
sudo systemctl enable --now olga-geo-monitor.timer
```

Проверить экземпляр можно через `systemctl list-timers olga-geo-monitor.timer` и `journalctl -u olga-geo-monitor.service`.
