//! Integration tests for the async runtime (`olga_telegram_bot::app`) against local mock
//! Telegram and OpenAI HTTP servers.

mod support;

use olga_telegram_bot::app::{
    ApiError, AppState, OpenAiConfig, PDF_MISSING_REPLY, Telegram, TelegramUpdate, ask_openai,
    dispatch_action, flush_warmup, process_update, run_ai_request, run_cli, run_polling,
};
use olga_telegram_bot::{
    BotAction, HELP_REPLY, KnowledgeCache, RATE_LIMIT_REPLY, ReplyMarkupKind, STOP_REPLY,
    WARMUP_SCHEDULE,
    db::{get_chat_history, load_bot_offset},
    now_ms,
};
use reqwest::Client;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;
use support::{MockServer, OK_MESSAGE, OK_TRUE, TestDb, openai_reply, temp_dir, wait_until};

const REFUSED_BASE: &str = "http://127.0.0.1:1";

fn tg(base: &str) -> Telegram {
    Telegram::new(Client::new(), base, "TEST_TOKEN")
}

fn openai_cfg(base: &str, dir: &Path) -> OpenAiConfig {
    let llms = dir.join("llms.txt");
    std::fs::write(&llms, "# Ольга Санкара\nПуть к себе через тело.\n").expect("write llms");
    OpenAiConfig {
        api_key: "sk-test".into(),
        base_url: format!("{base}/v1"),
        model: "gpt-test".into(),
        llms_txt_path: llms.to_string_lossy().into_owned(),
    }
}

fn make_state(
    tg_base: &str,
    db: &TestDb,
    dir: &Path,
    openai: Option<OpenAiConfig>,
    rate_limit: usize,
) -> AppState {
    let pdf = dir.join("guide.pdf");
    std::fs::write(&pdf, b"%PDF-1.4 test").expect("write pdf");
    AppState::new(
        tg(tg_base),
        Client::new(),
        pdf.to_string_lossy().into_owned(),
        openai,
        KnowledgeCache::new(dir.join("llms.txt").to_string_lossy().into_owned()),
        db.pool.clone(),
        rate_limit,
    )
}

fn chat_id_of(body: &str) -> i64 {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["chat_id"].as_i64())
        .unwrap_or(0)
}

fn text_of(body: &str) -> String {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["text"].as_str().map(str::to_string))
        .unwrap_or_default()
}

fn update(value: Value) -> TelegramUpdate {
    serde_json::from_value(value).expect("valid update")
}

// ---------------------------------------------------------------------------
// Telegram HTTP helpers
// ---------------------------------------------------------------------------

#[tokio::test]
async fn telegram_send_text_success_with_and_without_markup() {
    let mock = MockServer::fixed(200, OK_MESSAGE);
    let t = tg(&format!("{}/", mock.base));
    t.send_text(1, "hello", ReplyMarkupKind::HelpMenu)
        .await
        .expect("send ok");
    t.send_text(2, "plain", ReplyMarkupKind::None)
        .await
        .expect("send ok");
    let bodies = mock.bodies("sendMessage");
    assert_eq!(bodies.len(), 2);
    assert!(bodies[0].contains("reply_markup"));
    assert!(!bodies[1].contains("reply_markup"));
    assert!(bodies[0].contains("link_preview_options"));
}

#[tokio::test]
async fn telegram_error_branches_map_to_api_error() {
    // Transport failure
    let err = tg(REFUSED_BASE)
        .send_text(1, "x", ReplyMarkupKind::None)
        .await
        .unwrap_err();
    assert_eq!(
        err,
        ApiError {
            status: 0,
            method: "sendMessage",
            retry_after_secs: None
        }
    );

    // Non-JSON body
    let bad_json = MockServer::fixed(200, "not json");
    let err = tg(&bad_json.base)
        .send_text(1, "x", ReplyMarkupKind::None)
        .await
        .unwrap_err();
    assert_eq!((err.status, err.retry_after_secs), (200, None));

    // ok=false with retry_after
    let limited = MockServer::fixed(429, r#"{"ok":false,"parameters":{"retry_after":7}}"#);
    let err = tg(&limited.base)
        .answer_callback_query("cb")
        .await
        .unwrap_err();
    assert_eq!(
        (err.status, err.method, err.retry_after_secs),
        (429, "answerCallbackQuery", Some(7))
    );

    // ok=false without parameters
    let refused = MockServer::fixed(403, r#"{"ok":false}"#);
    let err = tg(&refused.base)
        .send_text(1, "x", ReplyMarkupKind::None)
        .await
        .unwrap_err();
    assert_eq!((err.status, err.retry_after_secs), (403, None));

    // ok=true but HTTP error status
    let weird = MockServer::fixed(500, OK_TRUE);
    let err = tg(&weird.base)
        .send_text(1, "x", ReplyMarkupKind::None)
        .await
        .unwrap_err();
    assert_eq!(err.status, 500);

    // ok=true but missing result
    let empty = MockServer::fixed(200, r#"{"ok":true}"#);
    let err = tg(&empty.base)
        .send_text(1, "x", ReplyMarkupKind::None)
        .await
        .unwrap_err();
    assert_eq!(err.status, 200);

    // Typing indicator swallows errors, callback answer succeeds
    tg(REFUSED_BASE).send_typing(1).await;
    let ok = MockServer::fixed(200, OK_TRUE);
    tg(&ok.base).send_typing(5).await;
    tg(&ok.base)
        .answer_callback_query("cb-1")
        .await
        .expect("answer ok");
    assert_eq!(ok.count("sendChatAction"), 1);
    assert!(ok.bodies("answerCallbackQuery")[0].contains("cb-1"));
}

#[tokio::test]
async fn send_pdf_guide_covers_missing_unreadable_success_and_failures() {
    let dir = temp_dir("pdf");
    let pdf = dir.join("guide.pdf");
    std::fs::write(&pdf, b"%PDF-1.4 fake guide").expect("write pdf");
    let pdf_str = pdf.to_string_lossy().into_owned();

    // Missing file -> friendly text fallback
    let mock = MockServer::fixed(200, OK_MESSAGE);
    tg(&mock.base)
        .send_pdf_guide(9, &dir.join("absent.pdf").to_string_lossy())
        .await
        .expect("fallback ok");
    assert_eq!(text_of(&mock.bodies("sendMessage")[0]), PDF_MISSING_REPLY);

    // Path exists but is a directory -> readPdf error
    let err = tg(&mock.base)
        .send_pdf_guide(9, &dir.to_string_lossy())
        .await
        .unwrap_err();
    assert_eq!((err.status, err.method), (0, "readPdf"));

    // Successful multipart upload
    tg(&mock.base)
        .send_pdf_guide(9, &pdf_str)
        .await
        .expect("upload ok");
    let doc = &mock.bodies("sendDocument")[0];
    assert!(doc.contains("5-ezhednevnyh-praktik.pdf"));
    assert!(doc.contains("application/pdf"));
    assert!(doc.contains("inline_keyboard"));

    // Transport error
    let err = tg(REFUSED_BASE)
        .send_pdf_guide(9, &pdf_str)
        .await
        .unwrap_err();
    assert_eq!((err.status, err.method), (0, "sendDocument"));

    // Telegram rejects the document
    let rejected = MockServer::fixed(400, r#"{"ok":false,"parameters":{"retry_after":3}}"#);
    let err = tg(&rejected.base)
        .send_pdf_guide(9, &pdf_str)
        .await
        .unwrap_err();
    assert_eq!(
        (err.status, err.method, err.retry_after_secs),
        (400, "sendDocument", Some(3))
    );

    // Non-JSON reply
    let garbage = MockServer::fixed(200, "<html>");
    let err = tg(&garbage.base)
        .send_pdf_guide(9, &pdf_str)
        .await
        .unwrap_err();
    assert_eq!(err.status, 200);

    std::fs::remove_dir_all(dir).ok();
}

// ---------------------------------------------------------------------------
// OpenAI helpers and configuration
// ---------------------------------------------------------------------------

#[test]
fn openai_config_from_lookup_defaults_overrides_and_missing_key() {
    let none = |_: &str| None::<String>;
    assert_eq!(OpenAiConfig::from_lookup(&none), None);

    let blank = |k: &str| (k == "OPENAI_API_KEY").then(|| "   ".to_string());
    assert_eq!(OpenAiConfig::from_lookup(&blank), None);

    let defaults = |k: &str| match k {
        "OPENAI_API_KEY" => Some(" sk-1 ".to_string()),
        "OPENAI_MODEL" => Some("  ".to_string()),
        _ => None,
    };
    let cfg = OpenAiConfig::from_lookup(&defaults).expect("cfg");
    assert_eq!(cfg.api_key, "sk-1");
    assert_eq!(cfg.base_url, "https://api.openai.com/v1");
    assert_eq!(cfg.model, olga_telegram_bot::DEFAULT_OPENAI_MODEL);
    assert_eq!(cfg.llms_txt_path, olga_telegram_bot::DEFAULT_LLMS_TXT_PATH);

    let overrides: HashMap<&str, &str> = HashMap::from([
        ("OPENAI_API_KEY", "sk-2"),
        ("OPENAI_BASE_URL", "http://proxy.local/v1///"),
        ("OPENAI_MODEL", "gpt-x"),
        ("LLMS_TXT_PATH", "/tmp/llms.txt"),
    ]);
    let lookup = |k: &str| overrides.get(k).map(|v| (*v).to_string());
    let cfg = OpenAiConfig::from_lookup(&lookup).expect("cfg");
    assert_eq!(cfg.base_url, "http://proxy.local/v1");
    assert_eq!(cfg.model, "gpt-x");
    assert_eq!(cfg.llms_txt_path, "/tmp/llms.txt");
}

#[tokio::test]
async fn ask_openai_success_and_every_failure_mode() {
    let dir = temp_dir("openai");
    let client = Client::new();

    let ok = MockServer::fixed(200, &openai_reply("**Мягко** наблюдайте за дыханием ❤️"));
    let reply = ask_openai(&client, &openai_cfg(&ok.base, &dir), "ctx", &[], "вопрос")
        .await
        .expect("reply");
    assert_eq!(reply, "Мягко наблюдайте за дыханием ❤️");
    let req: Value = serde_json::from_str(&ok.bodies("completions")[0]).expect("json body");
    assert_eq!(req["model"], "gpt-test");

    assert_eq!(
        ask_openai(&client, &openai_cfg(REFUSED_BASE, &dir), "", &[], "q").await,
        Err(0)
    );
    let server_err = MockServer::fixed(503, "{}");
    assert_eq!(
        ask_openai(&client, &openai_cfg(&server_err.base, &dir), "", &[], "q").await,
        Err(503)
    );
    let bad_json = MockServer::fixed(200, "not-json");
    assert_eq!(
        ask_openai(&client, &openai_cfg(&bad_json.base, &dir), "", &[], "q").await,
        Err(200)
    );
    let no_choices = MockServer::fixed(200, r#"{"choices":[]}"#);
    assert_eq!(
        ask_openai(&client, &openai_cfg(&no_choices.base, &dir), "", &[], "q").await,
        Err(200)
    );

    std::fs::remove_dir_all(dir).ok();
}

// ---------------------------------------------------------------------------
// AI request pipeline
// ---------------------------------------------------------------------------

#[tokio::test]
async fn run_ai_request_closed_semaphore_rate_limit_and_disabled_openai() {
    let db = TestDb::new().await;
    let dir = temp_dir("ai-guards");
    let mock = MockServer::fixed(200, OK_MESSAGE);

    // Closed semaphore -> silently returns
    let closed = make_state(&mock.base, &db, &dir, None, 5);
    closed.ai_semaphore.close();
    run_ai_request(closed, 1, "hi".into()).await;
    assert_eq!(mock.count("sendMessage"), 0);

    // Rate limit of zero -> polite limit reply
    let limited = make_state(&mock.base, &db, &dir, None, 0);
    run_ai_request(limited, 2, "hi".into()).await;
    assert_eq!(text_of(&mock.bodies("sendMessage")[0]), RATE_LIMIT_REPLY);

    // OpenAI disabled -> help menu
    let disabled = make_state(&mock.base, &db, &dir, None, 5);
    run_ai_request(disabled, 3, "hi".into()).await;
    assert_eq!(text_of(&mock.bodies("sendMessage")[1]), HELP_REPLY);

    std::fs::remove_dir_all(dir).ok();
}

#[tokio::test]
async fn run_ai_request_success_failure_and_delivery_error() {
    let db = TestDb::new().await;
    let dir = temp_dir("ai-flow");

    // Success: reply delivered + both turns stored in history
    let ok = MockServer::start(|method, _| match method {
        "completions" => (200, openai_reply("Тёплый ответ про фасции ❤️")),
        _ => (200, OK_MESSAGE.to_string()),
    });
    let state = make_state(&ok.base, &db, &dir, Some(openai_cfg(&ok.base, &dir)), 5);
    run_ai_request(state.clone(), 77, "Как снять зажим?".into()).await;
    assert_eq!(ok.count("sendChatAction"), 1);
    assert_eq!(
        text_of(&ok.bodies("sendMessage")[0]),
        "Тёплый ответ про фасции ❤️"
    );
    let history = get_chat_history(&db.pool, 77).await.expect("history");
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].role, "user");
    assert_eq!(history[1].role, "assistant");

    // OpenAI fails -> help fallback
    let failing = MockServer::start(|method, _| match method {
        "completions" => (500, "{}".to_string()),
        _ => (200, OK_MESSAGE.to_string()),
    });
    let dir2 = temp_dir("ai-flow-fail");
    let state = make_state(
        &failing.base,
        &db,
        &dir2,
        Some(openai_cfg(&failing.base, &dir2)),
        5,
    );
    run_ai_request(state, 78, "вопрос".into()).await;
    assert_eq!(text_of(&failing.bodies("sendMessage")[0]), HELP_REPLY);

    // OpenAI succeeds but storing and delivery fail -> logged, no panic
    db.sql("DROP TABLE chat_history").await;
    let undeliverable = MockServer::start(|method, _| match method {
        "completions" => (200, openai_reply("Ответ")),
        _ => (400, r#"{"ok":false}"#.to_string()),
    });
    let dir3 = temp_dir("ai-flow-undeliverable");
    let state = make_state(
        &undeliverable.base,
        &db,
        &dir3,
        Some(openai_cfg(&undeliverable.base, &dir3)),
        5,
    );
    run_ai_request(state, 79, "вопрос".into()).await;
    assert_eq!(undeliverable.count("sendMessage"), 1);

    for d in [dir, dir2, dir3] {
        std::fs::remove_dir_all(d).ok();
    }
}

// ---------------------------------------------------------------------------
// Dispatch and update processing
// ---------------------------------------------------------------------------

#[tokio::test]
async fn dispatch_action_reports_delivery_failures_and_spawns_ai_tasks() {
    let db = TestDb::new().await;
    let dir = temp_dir("dispatch");
    let failing = make_state(REFUSED_BASE, &db, &dir, None, 5);
    assert!(
        dispatch_action(&failing, BotAction::SendGuide(1))
            .await
            .is_none()
    );
    assert!(
        dispatch_action(
            &failing,
            BotAction::SendText {
                chat_id: 1,
                text: "x",
                markup: ReplyMarkupKind::None,
            },
        )
        .await
        .is_none()
    );

    let mock = MockServer::fixed(200, OK_MESSAGE);
    let ok = make_state(&mock.base, &db, &dir, None, 5);
    assert!(
        dispatch_action(&ok, BotAction::SendGuide(4))
            .await
            .is_none()
    );
    assert_eq!(mock.count("sendDocument"), 1);
    let handle = dispatch_action(
        &ok,
        BotAction::AskOpenAi {
            chat_id: 4,
            user_text: "привет".into(),
        },
    )
    .await
    .expect("spawned AI task");
    handle.await.expect("AI task completes");
    assert_eq!(text_of(&mock.bodies("sendMessage")[0]), HELP_REPLY);

    std::fs::remove_dir_all(dir).ok();
}

#[tokio::test]
async fn process_update_handles_callbacks_messages_and_database_errors() {
    let db = TestDb::new().await;
    let dir = temp_dir("process");
    let mock = MockServer::fixed(200, OK_MESSAGE);
    let state = make_state(&mock.base, &db, &dir, None, 5);

    // Callback with action + private message free text (AI task) in one update
    let handles = process_update(
        &state,
        update(json!({
            "update_id": 1,
            "callback_query": {
                "id": "cb-stop",
                "data": "stop",
                "message": { "chat": { "id": 10, "type": "private" }, "text": "menu" }
            },
            "message": { "chat": { "id": 10, "type": "private" }, "text": "Как начать?" }
        })),
    )
    .await;
    assert_eq!(handles.len(), 1);
    for h in handles {
        h.await.expect("task");
    }
    assert_eq!(mock.count("answerCallbackQuery"), 1);
    let texts: Vec<String> = mock
        .bodies("sendMessage")
        .iter()
        .map(|b| text_of(b))
        .collect();
    assert!(texts.contains(&STOP_REPLY.to_string()));
    assert!(texts.contains(&HELP_REPLY.to_string()));

    // Callback without message and group message -> ignored
    let before = mock.count("sendMessage");
    let handles = process_update(
        &state,
        update(json!({
            "update_id": 2,
            "callback_query": { "id": "cb-empty", "data": "guide" },
            "message": { "chat": { "id": -5, "type": "group" }, "text": "/guide" }
        })),
    )
    .await;
    assert!(handles.is_empty());
    assert_eq!(mock.count("sendMessage"), before);

    // Database failures are logged for both callback and message paths
    db.sql("DROP TABLE subscribers, chat_history").await;
    let handles = process_update(
        &state,
        update(json!({
            "update_id": 3,
            "callback_query": {
                "id": "cb-series",
                "data": "series",
                "message": { "chat": { "id": 11, "type": "private" } }
            },
            "message": { "chat": { "id": 11, "type": "private" }, "text": "/reset" }
        })),
    )
    .await;
    assert!(handles.is_empty());
    assert_eq!(mock.count("sendMessage"), before);

    std::fs::remove_dir_all(dir).ok();
}

// ---------------------------------------------------------------------------
// Warmup flushing
// ---------------------------------------------------------------------------

#[tokio::test]
async fn flush_warmup_handles_success_403_429_and_other_errors() {
    let db = TestDb::new().await;
    let dir = temp_dir("warmup");
    let mock = MockServer::start(|_, body| match chat_id_of(body) {
        1 => (200, OK_MESSAGE.to_string()),
        2 => (403, r#"{"ok":false}"#.to_string()),
        3 => (
            429,
            r#"{"ok":false,"parameters":{"retry_after":0}}"#.to_string(),
        ),
        _ => (500, r#"{"ok":false}"#.to_string()),
    });
    let state = make_state(&mock.base, &db, &dir, None, 5);
    let past = now_ms() - 1_000;
    db.sql(&format!(
        "INSERT INTO subscribers (chat_id, last_sent_day, next_send_at_ms)
         VALUES (1, 0, {past}), (2, 0, {past}), (3, 6, {past}), (4, 2, {past})"
    ))
    .await;

    flush_warmup(&state, now_ms()).await;
    assert_eq!(mock.count("sendMessage"), 4);
    assert!(
        mock.bodies("sendMessage")
            .iter()
            .any(|b| text_of(b) == WARMUP_SCHEDULE[0].text)
    );

    let rows = db
        .pool
        .get()
        .await
        .expect("connect")
        .query(
            "SELECT last_sent_day, next_send_at_ms FROM subscribers ORDER BY chat_id",
            &[],
        )
        .await
        .expect("rows");
    let rows: Vec<(i64, Option<i64>)> = rows.iter().map(|r| (r.get(0), r.get(1))).collect();
    assert_eq!(rows[0].0, 1);
    assert!(rows[0].1.is_some());
    assert_eq!(rows[1], (0, None));
    assert_eq!(rows[2].0, 6);
    assert_eq!(rows[3].0, 2);

    std::fs::remove_dir_all(dir).ok();
}

#[tokio::test]
async fn flush_warmup_logs_mark_and_query_failures() {
    let db = TestDb::new().await;
    let dir = temp_dir("warmup-errors");
    let mock = MockServer::fixed(200, OK_MESSAGE);
    let state = make_state(&mock.base, &db, &dir, None, 5);
    // The constraint accepts the subscriber but rejects the next step.
    db.sql(
        "INSERT INTO subscribers (chat_id, last_sent_day, next_send_at_ms) VALUES (5, 0, 1);
         ALTER TABLE subscribers ADD CONSTRAINT blocked CHECK (last_sent_day = 0)",
    )
    .await;
    flush_warmup(&state, now_ms()).await;
    assert_eq!(mock.count("sendMessage"), 1);

    db.sql("DROP TABLE subscribers").await;
    flush_warmup(&state, now_ms()).await;
    assert_eq!(mock.count("sendMessage"), 1);

    std::fs::remove_dir_all(dir).ok();
}

// ---------------------------------------------------------------------------
// Polling loop
// ---------------------------------------------------------------------------

#[tokio::test]
async fn run_polling_processes_updates_retries_and_persists_offset() {
    let db = TestDb::new().await;
    let dir = temp_dir("polling");
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let calls_srv = std::sync::Arc::clone(&calls);
    let mock = MockServer::start(move |method, _| match method {
        "getUpdates" => {
            let n = calls_srv.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            match n {
                0 => (
                    200,
                    json!({ "ok": true, "result": [
                        { "update_id": 41, "message": { "chat": { "id": 20, "type": "private" }, "text": "/help" } },
                        { "update_id": 42, "callback_query": { "id": "c", "data": "test",
                            "message": { "chat": { "id": 20, "type": "private" } } } }
                    ]})
                    .to_string(),
                ),
                1 => (429, r#"{"ok":false,"parameters":{"retry_after":0}}"#.to_string()),
                _ => (200, r#"{"ok":true,"result":[]}"#.to_string()),
            }
        }
        _ => (200, OK_MESSAGE.to_string()),
    });
    let state = make_state(&mock.base, &db, &dir, None, 5);
    let log = std::sync::Arc::clone(&mock.log);
    let final_offset = run_polling(state.clone(), 0, async move {
        wait_until(|| support::bodies(&log, "getUpdates").len() >= 4).await;
    })
    .await;
    assert_eq!(final_offset, 43);
    assert_eq!(load_bot_offset(&db.pool).await.expect("offset"), 43);
    assert!(mock.count("sendMessage") >= 2);
    assert!(mock.bodies("getUpdates")[1].contains("\"offset\":43"));

    std::fs::remove_dir_all(dir).ok();
}

#[tokio::test]
async fn run_polling_shuts_down_during_backoff_and_logs_offset_errors() {
    let db = TestDb::new().await;
    // Shutdown while sleeping in the error backoff branch
    let dir = temp_dir("polling-backoff");
    let mock = MockServer::fixed(502, r#"{"ok":false,"parameters":{"retry_after":60}}"#);
    let state = make_state(&mock.base, &db, &dir, None, 5);
    let log = std::sync::Arc::clone(&mock.log);
    let offset = run_polling(state, 7, async move {
        wait_until(|| !support::bodies(&log, "getUpdates").is_empty()).await;
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    })
    .await;
    assert_eq!(offset, 7);

    // Offset persistence failure is logged, loop keeps running
    let dir2 = temp_dir("polling-offset");
    let mock2 = MockServer::start(|method, _| {
        match method {
        "getUpdates" => (
            200,
            json!({ "ok": true, "result": [
                { "update_id": 5, "message": { "chat": { "id": -1, "type": "group" }, "text": "hi" } }
            ]})
            .to_string(),
        ),
        _ => (200, OK_MESSAGE.to_string()),
    }
    });
    let state2 = make_state(&mock2.base, &db, &dir2, None, 5);
    db.sql("DROP TABLE bot_state").await;
    let log2 = std::sync::Arc::clone(&mock2.log);
    let offset2 = run_polling(state2, 0, async move {
        wait_until(|| !support::bodies(&log2, "getUpdates").is_empty()).await;
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    })
    .await;
    assert_eq!(offset2, 6);

    for d in [dir, dir2] {
        std::fs::remove_dir_all(d).ok();
    }
}

// ---------------------------------------------------------------------------
// CLI entry point
// ---------------------------------------------------------------------------

fn lookup_from(map: HashMap<String, String>) -> impl Fn(&str) -> Option<String> {
    move |k: &str| map.get(k).cloned()
}

#[tokio::test]
async fn run_cli_ask_mode_exit_codes() {
    let dir = temp_dir("cli-ask");
    let none = HashMap::new();

    assert_eq!(
        run_cli(
            vec!["--ask".into(), "  ".into()],
            lookup_from(none.clone()),
            async {}
        )
        .await,
        2
    );
    assert_eq!(
        run_cli(
            vec!["--ask".into(), "вопрос".into()],
            lookup_from(none),
            async {}
        )
        .await,
        1
    );

    let ok = MockServer::fixed(200, &openai_reply("Ответ бота"));
    let cfg = openai_cfg(&ok.base, &dir);
    let env_ok = HashMap::from([
        ("OPENAI_API_KEY".to_string(), cfg.api_key.clone()),
        ("OPENAI_BASE_URL".to_string(), cfg.base_url.clone()),
        ("LLMS_TXT_PATH".to_string(), cfg.llms_txt_path.clone()),
    ]);
    assert_eq!(
        run_cli(
            vec!["--ask".into(), "Как".into(), "дышать?".into()],
            lookup_from(env_ok.clone()),
            async {}
        )
        .await,
        0
    );
    let req = &ok.bodies("completions")[0];
    assert!(req.contains("Как дышать?"));

    // The catalog adds a link to the prompt, and a broken database does not block the answer.
    let db = TestDb::new().await;
    db.add_catalog("Дыхание", "https://example.com/breath/", "Как дышать мягко")
        .await;
    for (database_url, found) in [
        (db.url.as_str(), true),
        ("postgres://nobody@127.0.0.1:1/none", false),
        ("not a url", false),
    ] {
        let mut env = env_ok.clone();
        env.insert("DATABASE_URL".into(), database_url.into());
        let args = vec!["--ask".into(), "Как дышать?".into()];
        assert_eq!(run_cli(args, lookup_from(env), async {}).await, 0);
        let prompt = ok.bodies("completions").pop().expect("request");
        assert_eq!(prompt.contains("https://example.com/breath/"), found);
    }

    let mut env_fail = env_ok;
    env_fail.insert("OPENAI_BASE_URL".into(), REFUSED_BASE.into());
    assert_eq!(
        run_cli(
            vec!["--ask".into(), "q".into()],
            lookup_from(env_fail),
            async {}
        )
        .await,
        1
    );

    std::fs::remove_dir_all(dir).ok();
}

#[tokio::test]
async fn run_cli_polling_mode_startup_paths() {
    let db = TestDb::new().await;
    let dir = temp_dir("cli-poll");

    // Missing / blank token
    assert_eq!(
        run_cli(vec![], lookup_from(HashMap::new()), async {}).await,
        1
    );
    let blank = HashMap::from([("TELEGRAM_BOT_TOKEN".to_string(), " ".to_string())]);
    assert_eq!(run_cli(vec![], lookup_from(blank), async {}).await, 1);

    // Missing, malformed and unreachable databases
    for database_url in [" ", "not a url", "postgres://nobody@127.0.0.1:1/none"] {
        let env = HashMap::from([
            ("TELEGRAM_BOT_TOKEN".to_string(), "T".to_string()),
            ("DATABASE_URL".to_string(), database_url.to_string()),
        ]);
        assert_eq!(run_cli(vec![], lookup_from(env), async {}).await, 1);
    }

    // Full startup with OpenAI disabled and enabled, immediate shutdown
    let mock = MockServer::fixed(200, r#"{"ok":true,"result":[]}"#);
    let base_env = HashMap::from([
        ("TELEGRAM_BOT_TOKEN".to_string(), "T".to_string()),
        ("TELEGRAM_API_BASE".to_string(), mock.base.clone()),
        ("DATABASE_URL".to_string(), db.url.clone()),
        (
            "GUIDE_PDF_PATH".to_string(),
            dir.join("guide.pdf").to_string_lossy().into_owned(),
        ),
    ]);
    assert_eq!(
        run_cli(
            vec!["unused-flag".into()],
            lookup_from(base_env.clone()),
            async {}
        )
        .await,
        0
    );

    let cfg = openai_cfg(&mock.base, &dir);
    let mut with_ai = base_env;
    with_ai.insert("OPENAI_API_KEY".into(), "sk".into());
    with_ai.insert("LLMS_TXT_PATH".into(), cfg.llms_txt_path);
    let log = std::sync::Arc::clone(&mock.log);
    assert_eq!(
        run_cli(vec![], lookup_from(with_ai), async move {
            wait_until(|| !support::bodies(&log, "getUpdates").is_empty()).await;
        })
        .await,
        0
    );

    std::fs::remove_dir_all(dir).ok();
}
