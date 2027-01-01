//! The bot's storage and commands against a real PostgreSQL.

mod support;

use deadpool_postgres::PoolError;
use olga_telegram_bot::db::{
    append_exchange, connect, create_tables, get_chat_history, get_due_warmup_messages,
    load_bot_offset, mark_step_sent, query_catalog_snippets, register_subscriber, save_bot_offset,
};
use olga_telegram_bot::{
    BotAction, DAY_MS, HELP_REPLY, RESET_REPLY, ReplyMarkupKind, STOP_REPLY, SeriesStatus,
    TEST_REPLY, TelegramCallbackQuery, TelegramChat, TelegramMessage, handle_callback,
    handle_message,
};
use support::TestDb;
use tokio_postgres::error::SqlState;

const START: i64 = 1_796_820_000_000;

fn msg(text: Option<&str>, chat_type: &str) -> TelegramMessage {
    TelegramMessage {
        chat: TelegramChat {
            id: 123,
            chat_type: chat_type.to_string(),
        },
        text: text.map(str::to_string),
    }
}

fn cb(data: Option<&str>, message: Option<TelegramMessage>) -> TelegramCallbackQuery {
    TelegramCallbackQuery {
        id: "cb-1".to_string(),
        data: data.map(str::to_string),
        message,
    }
}

async fn send(db: &TestDb, text: &str, now: i64) -> Option<BotAction> {
    handle_message(&db.pool, &msg(Some(text), "private"), now)
        .await
        .unwrap()
}

async fn press(db: &TestDb, data: &str) -> Option<BotAction> {
    handle_callback(&db.pool, &cb(Some(data), Some(msg(None, "private"))), START)
        .await
        .unwrap()
}

fn reply(text: &'static str, markup: ReplyMarkupKind) -> Option<BotAction> {
    Some(BotAction::SendText {
        chat_id: 123,
        text,
        markup,
    })
}

fn series(status: SeriesStatus) -> Option<BotAction> {
    let markup = match status {
        SeriesStatus::Completed => ReplyMarkupKind::HelpMenu,
        SeriesStatus::Started | SeriesStatus::Active => ReplyMarkupKind::TestMenu,
    };
    reply(status.reply_text(), markup)
}

async fn due_days(db: &TestDb, now: i64) -> Vec<i64> {
    let due = get_due_warmup_messages(&db.pool, now).await.unwrap();
    due.into_iter().map(|message| message.day).collect()
}

#[tokio::test]
async fn late_send_restarts_daily_interval_without_backlog_burst() {
    let db = TestDb::new().await;
    let late = START + 9 * DAY_MS;
    register_subscriber(&db.pool, 123, START).await.unwrap();
    assert_eq!(due_days(&db, late).await, [1]);

    mark_step_sent(&db.pool, 123, 1, late).await.unwrap();
    assert!(due_days(&db, late + 60_000).await.is_empty());
    assert_eq!(due_days(&db, late + DAY_MS).await, [2]);
}

#[tokio::test]
async fn completed_series_does_not_replay_after_a_restart() {
    let db = TestDb::new().await;
    register_subscriber(&db.pool, 123, START).await.unwrap();
    for step in 1..=7 {
        let now = START + step * DAY_MS;
        assert_eq!(due_days(&db, now).await, [step]);
        mark_step_sent(&db.pool, 123, step, now).await.unwrap();
    }

    let restarted = connect(&db.url).unwrap();
    create_tables(&restarted).await.unwrap();
    assert_eq!(
        register_subscriber(&restarted, 123, START + 8 * DAY_MS)
            .await
            .unwrap(),
        SeriesStatus::Completed
    );
    assert_eq!(
        send(&db, "/series", START).await,
        series(SeriesStatus::Completed)
    );
    assert!(due_days(&db, START + 30 * DAY_MS).await.is_empty());
}

#[tokio::test]
async fn skipped_registration_with_no_existing_subscriber_is_not_confirmed() {
    let db = TestDb::new().await;
    db.sql(
        "CREATE FUNCTION skip_registration() RETURNS trigger LANGUAGE plpgsql
            AS $$ BEGIN RETURN NULL; END $$;
         CREATE TRIGGER skip_registration BEFORE INSERT ON subscribers
            FOR EACH ROW EXECUTE FUNCTION skip_registration();",
    )
    .await;
    let message = msg(Some("/series"), "private");
    assert!(handle_message(&db.pool, &message, START).await.is_err());
    assert!(due_days(&db, START + DAY_MS).await.is_empty());
}

#[tokio::test]
async fn guide_does_not_subscribe_and_stop_pauses_the_series() {
    let db = TestDb::new().await;
    let guide = Some(BotAction::SendGuide(123));
    assert_eq!(send(&db, "/start guide5", START).await, guide);
    assert_eq!(send(&db, "/guide@SankaraBot", START).await, guide);
    let group = msg(Some("/series"), "group");
    assert_eq!(handle_message(&db.pool, &group, START).await.unwrap(), None);
    assert!(due_days(&db, START + 20 * DAY_MS).await.is_empty());

    assert_eq!(
        send(&db, "/series", START).await,
        series(SeriesStatus::Started)
    );
    assert_eq!(
        send(&db, "/series", START + 30_000).await,
        series(SeriesStatus::Active)
    );
    assert!(due_days(&db, START + DAY_MS - 1).await.is_empty());
    assert_eq!(due_days(&db, START + DAY_MS).await, [1]);

    let paused = reply(STOP_REPLY, ReplyMarkupKind::HelpMenu);
    assert_eq!(send(&db, "/stop", START + DAY_MS).await, paused);
    assert!(due_days(&db, START + 20 * DAY_MS).await.is_empty());
    assert_eq!(
        send(&db, "/series", START + 20 * DAY_MS).await,
        series(SeriesStatus::Started)
    );
    assert_eq!(due_days(&db, START + 21 * DAY_MS).await, [1]);
}

#[tokio::test]
async fn messages_and_buttons_lead_to_the_expected_actions() {
    let db = TestDb::new().await;
    assert_eq!(
        send(&db, "  Чувствую напряжение в шее ", START).await,
        Some(BotAction::AskOpenAi {
            chat_id: 123,
            user_text: "Чувствую напряжение в шее".to_string(),
        })
    );
    let help = reply(HELP_REPLY, ReplyMarkupKind::HelpMenu);
    assert_eq!(send(&db, "/help", START).await, help);
    let test = reply(TEST_REPLY, ReplyMarkupKind::TestMenu);
    assert_eq!(send(&db, "/test", START).await, test);
    assert_eq!(send(&db, "   ", START).await, None);
    let photo = msg(None, "private");
    assert_eq!(handle_message(&db.pool, &photo, START).await.unwrap(), None);

    append_exchange(&db.pool, 123, "вопрос", "ответ", START)
        .await
        .unwrap();
    let reset = reply(RESET_REPLY, ReplyMarkupKind::HelpMenu);
    assert_eq!(send(&db, "/reset", START).await, reset);
    assert!(get_chat_history(&db.pool, 123).await.unwrap().is_empty());

    assert_eq!(press(&db, "guide").await, Some(BotAction::SendGuide(123)));
    assert_eq!(press(&db, "series").await, series(SeriesStatus::Started));
    let paused = reply(STOP_REPLY, ReplyMarkupKind::HelpMenu);
    assert_eq!(press(&db, "stop").await, paused);
    assert_eq!(press(&db, "test").await, test);
    assert_eq!(press(&db, "   ").await, None);
    assert_eq!(press(&db, "unknown_btn").await, None);
    for ignored in [
        cb(Some("series"), None),
        cb(Some("series"), Some(msg(None, "group"))),
        cb(None, Some(msg(None, "private"))),
    ] {
        assert_eq!(
            handle_callback(&db.pool, &ignored, START).await.unwrap(),
            None
        );
    }
}

#[tokio::test]
async fn history_keeps_the_latest_messages_and_the_offset_survives_a_restart() {
    let db = TestDb::new().await;
    assert_eq!(load_bot_offset(&db.pool).await.unwrap(), 0);
    save_bot_offset(&db.pool, 42_001).await.unwrap();
    save_bot_offset(&db.pool, 42_015).await.unwrap();
    append_exchange(&db.pool, 7, "other chat", "answer", START)
        .await
        .unwrap();
    for i in 1..=6 {
        append_exchange(&db.pool, 99, &format!("q{i}"), &format!("a{i}"), START + i)
            .await
            .unwrap();
    }

    let restarted = connect(&db.url).unwrap();
    assert_eq!(load_bot_offset(&restarted).await.unwrap(), 42_015);
    let history = get_chat_history(&restarted, 99).await.unwrap();
    let contents: Vec<_> = history.iter().map(|turn| turn.content.as_str()).collect();
    assert_eq!(contents, ["q3", "a3", "q4", "a4", "q5", "a5", "q6", "a6"]);
    assert_eq!(history[0].role, "user");
    assert_eq!(history[1].role, "assistant");
    assert_eq!(get_chat_history(&restarted, 7).await.unwrap().len(), 2);
}

#[tokio::test]
async fn the_pool_recovers_after_postgresql_closes_its_connections() {
    let db = TestDb::new().await;
    save_bot_offset(&db.pool, 5).await.unwrap();
    let other = connect(&db.url).unwrap();
    let pid: i32 = {
        let client = db.pool.get().await.unwrap();
        client
            .query_one("SELECT pg_backend_pid()", &[])
            .await
            .unwrap()
            .get(0)
    };
    let admin = other.get().await.unwrap();
    admin
        .execute("SELECT pg_terminate_backend($1)", &[&pid])
        .await
        .unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    assert_eq!(load_bot_offset(&db.pool).await.unwrap(), 5);
}

#[tokio::test]
async fn catalog_search_finds_russian_inflections_and_prefers_titles() {
    let db = TestDb::new().await;
    assert!(
        query_catalog_snippets(&db.pool, "дыхание", 3)
            .await
            .is_err()
    );
    assert!(
        query_catalog_snippets(&db.pool, "!!!", 3)
            .await
            .unwrap()
            .is_empty()
    );

    let plexus = "https://example.com/plexus/";
    db.add_catalog(
        "Дневник",
        "https://example.com/diary/",
        "Про  солнечный\nдень",
    )
    .await;
    db.add_catalog("Солнечное сплетение", plexus, "Снятие напряжения")
        .await;
    db.add_catalog("Другое", "https://example.com/other/", "Ничего общего")
        .await;
    let hits = query_catalog_snippets(&db.pool, "блок в солнечном сплетении", 3)
        .await
        .unwrap();
    assert_eq!(
        hits,
        [
            "- Солнечное сплетение (https://example.com/plexus/): Снятие напряжения",
            "- Дневник (https://example.com/diary/): Про солнечный день"
        ]
    );
    let long_question = "раз два три четыре пять шесть семь восемь девять солнечный";
    assert!(
        query_catalog_snippets(&db.pool, long_question, 3)
            .await
            .unwrap()
            .is_empty(),
        "only the first ten search terms count"
    );
    let first = query_catalog_snippets(&db.pool, "солнечный", 1)
        .await
        .unwrap();
    assert_eq!(first.len(), 1);
    assert!(first[0].contains(plexus));
}

#[tokio::test]
async fn concurrent_replies_retain_complete_pairs_with_a_bounded_history() {
    let db = TestDb::new().await;
    let mut tasks = tokio::task::JoinSet::new();
    for i in 0..12 {
        let pool = db.pool.clone();
        tasks.spawn(async move {
            append_exchange(&pool, 99, &format!("q{i}"), &format!("a{i}"), START)
                .await
                .unwrap();
        });
    }
    while let Some(task) = tasks.join_next().await {
        task.unwrap();
    }
    let history = get_chat_history(&db.pool, 99).await.unwrap();
    assert_eq!(history.len(), 8);
    for pair in history.as_chunks::<2>().0 {
        assert_eq!(pair[0].role, "user");
        assert_eq!(pair[1].role, "assistant");
        assert_eq!(pair[0].content[1..], pair[1].content[1..]);
    }
    let count: i64 = db
        .pool
        .get()
        .await
        .unwrap()
        .query_one("SELECT COUNT(*) FROM chat_history", &[])
        .await
        .unwrap()
        .get(0);
    assert_eq!(count, 8);
}

async fn assert_failed_exchange(db: &TestDb, chat_id: i64, code: SqlState) {
    let err = append_exchange(&db.pool, chat_id, "question", "answer", START)
        .await
        .unwrap_err();
    let PoolError::Backend(err) = err else {
        panic!("expected a PostgreSQL error, got {err:?}");
    };
    assert_eq!(err.code(), Some(&code));
    assert!(
        get_chat_history(&db.pool, chat_id)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn failed_transaction_start_leaves_the_connection_usable() {
    let db = TestDb::new().await;
    // Return the only open connection to the pool with an aborted transaction.
    let client = db.pool.get().await.unwrap();
    client
        .batch_execute("BEGIN; SELECT 1 / 0")
        .await
        .unwrap_err();
    drop(client);

    assert_failed_exchange(&db, 99, SqlState::IN_FAILED_SQL_TRANSACTION).await;
    append_exchange(&db.pool, 99, "retry", "answer", START)
        .await
        .unwrap();
    assert_eq!(get_chat_history(&db.pool, 99).await.unwrap().len(), 2);
}

#[tokio::test]
async fn busy_chat_rejects_a_competing_write_but_allows_other_chats() {
    let db = TestDb::new().await;
    let mut client = db.pool.get().await.unwrap();
    let writer = client.transaction().await.unwrap();
    // Advisory locks span schemas. Use a unique chat ID per PostgreSQL session.
    let chat_id: i64 = writer
        .query_one(
            "SELECT -pg_backend_pid()::bigint, pg_advisory_xact_lock(-pg_backend_pid()::bigint)",
            &[],
        )
        .await
        .unwrap()
        .get(0);
    db.sql("SET lock_timeout = '50ms'").await;
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        assert_failed_exchange(&db, chat_id, SqlState::LOCK_NOT_AVAILABLE).await;
        append_exchange(&db.pool, -chat_id, "other", "answer", START)
            .await
            .unwrap();
    })
    .await
    .expect("chat history writes stalled");
    writer.rollback().await.unwrap();
    append_exchange(&db.pool, chat_id, "retry", "answer", START)
        .await
        .unwrap();
}

#[tokio::test]
async fn deferred_constraint_failure_at_commit_rolls_back_both_messages() {
    let db = TestDb::new().await;
    db.sql(
        "ALTER TABLE chat_history ADD FOREIGN KEY (chat_id)
            REFERENCES subscribers(chat_id) DEFERRABLE INITIALLY DEFERRED",
    )
    .await;
    assert_failed_exchange(&db, 99, SqlState::FOREIGN_KEY_VIOLATION).await;
}

#[tokio::test]
async fn failed_history_pruning_rolls_back_the_new_exchange() {
    let db = TestDb::new().await;
    for _ in 0..4 {
        append_exchange(&db.pool, 99, "q", "a", START)
            .await
            .unwrap();
    }
    let before = get_chat_history(&db.pool, 99).await.unwrap();
    db.sql(
        "CREATE TABLE pinned (turn BIGINT REFERENCES chat_history(id));
            INSERT INTO pinned SELECT min(id) FROM chat_history;",
    )
    .await;
    assert!(
        append_exchange(&db.pool, 99, "new", "reply", START)
            .await
            .is_err()
    );
    assert_eq!(get_chat_history(&db.pool, 99).await.unwrap(), before);
}

#[tokio::test]
async fn unavailable_storage_does_not_confirm_a_command_or_reset_the_offset() {
    let db = TestDb::new().await;
    db.pool.close();
    for command in ["/series", "/stop", "/reset"] {
        let message = msg(Some(command), "private");
        assert!(handle_message(&db.pool, &message, START).await.is_err());
    }
    assert!(load_bot_offset(&db.pool).await.is_err());
    assert!(save_bot_offset(&db.pool, 10).await.is_err());
    assert!(get_due_warmup_messages(&db.pool, START).await.is_err());
    assert!(mark_step_sent(&db.pool, 123, 1, START).await.is_err());
    assert!(get_chat_history(&db.pool, 123).await.is_err());
    assert!(
        append_exchange(&db.pool, 123, "q", "a", START)
            .await
            .is_err()
    );
    // Local help remains available without database access.
    assert_eq!(
        send(&db, "/help", START).await,
        reply(HELP_REPLY, ReplyMarkupKind::HelpMenu)
    );
}

#[tokio::test]
async fn incompatible_schema_fails_instead_of_reporting_success() {
    let db = TestDb::new().await;
    db.sql(
        "DROP TABLE bot_state, subscribers; CREATE TABLE subscribers (chat_id BIGINT PRIMARY KEY);",
    )
    .await;
    assert!(create_tables(&db.pool).await.is_err());
    assert!(load_bot_offset(&db.pool).await.is_err());
    let stop = msg(Some("/stop"), "private");
    assert!(handle_message(&db.pool, &stop, START).await.is_err());
}

#[tokio::test]
async fn a_subscriber_rejected_by_the_database_is_not_reported_as_active() {
    let db = TestDb::new().await;
    db.sql(
        "CREATE FUNCTION skip_row() RETURNS trigger LANGUAGE plpgsql AS 'BEGIN RETURN NULL; END';
         CREATE TRIGGER skip_row BEFORE INSERT ON subscribers
         FOR EACH ROW EXECUTE FUNCTION skip_row();",
    )
    .await;
    assert!(register_subscriber(&db.pool, 123, START).await.is_err());
}

#[tokio::test]
async fn an_exchange_is_stored_only_after_every_transaction_step() {
    let db = TestDb::new().await;
    // The pool returns the same connection, so its broken transaction blocks BEGIN.
    let client = db.pool.get().await.unwrap();
    assert!(client.batch_execute("BEGIN; SELECT 1/0").await.is_err());
    drop(client);
    assert!(
        append_exchange(&db.pool, 99, "q", "a", START)
            .await
            .is_err()
    );
    db.sql("ROLLBACK; SET lock_timeout = '50ms'").await;

    // Another writer holds the lock of this chat.
    let other = connect(&db.url).unwrap().get().await.unwrap();
    let lock = "SELECT pg_advisory_lock(99)";
    other.batch_execute(lock).await.unwrap();
    assert!(
        append_exchange(&db.pool, 99, "q", "a", START)
            .await
            .is_err()
    );
    other
        .batch_execute("SELECT pg_advisory_unlock(99)")
        .await
        .unwrap();

    // A deferred check runs only at COMMIT.
    db.sql(
        "CREATE FUNCTION reject() RETURNS trigger LANGUAGE plpgsql
         AS 'BEGIN RAISE EXCEPTION ''rejected''; END';
         CREATE CONSTRAINT TRIGGER reject AFTER INSERT ON chat_history
         DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION reject();",
    )
    .await;
    assert!(
        append_exchange(&db.pool, 99, "q", "a", START)
            .await
            .is_err()
    );
    assert!(get_chat_history(&db.pool, 99).await.unwrap().is_empty());
}
