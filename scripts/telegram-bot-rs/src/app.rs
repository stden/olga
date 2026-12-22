//! Async runtime for the Telegram bot: Telegram/OpenAI HTTP helpers, update dispatch,
//! warmup flushing, the long-polling loop and the CLI entry point.
//!
//! Everything here is injectable (Telegram API base URL, shutdown future, env lookup)
//! so that the whole runtime can be exercised against local mock HTTP servers.

use crate::{
    BotAction, ChatTurn, DEFAULT_LLMS_TXT_PATH, DEFAULT_OPENAI_BASE_URL, DEFAULT_OPENAI_MODEL,
    DEFAULT_PDF_PATH, DEFAULT_RATE_LIMIT_PER_HOUR, FLUSH_INTERVAL_MS, GUIDE_CAPTION,
    GUIDE_FILENAME, HELP_REPLY, KnowledgeCache, MAX_UPDATES, RATE_LIMIT_REPLY, RateLimiter,
    ReplyMarkupKind, TelegramCallbackQuery, TelegramMessage, build_openai_request_body,
    build_system_prompt,
    db::{
        DbResult, append_exchange, connect, create_tables, get_chat_history,
        get_due_warmup_messages, load_bot_offset, mark_step_sent, query_catalog_snippets,
        save_bot_offset, stop_subscriber,
    },
    extract_openai_reply, handle_callback, handle_message, now_ms,
};
use deadpool_postgres::Pool;
use reqwest::Client;
use reqwest::multipart::{Form, Part};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::fs;
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Semaphore;
use tokio::task::JoinHandle;

pub const MAX_CONCURRENT_OPENAI: usize = 8;
pub const DEFAULT_TELEGRAM_API_BASE: &str = "https://api.telegram.org";
pub use crate::PDF_MISSING_REPLY;

#[derive(Debug, Deserialize)]
struct TelegramResponse<T> {
    ok: bool,
    result: Option<T>,
    parameters: Option<TelegramErrorParams>,
}

#[derive(Debug, Deserialize)]
struct TelegramErrorParams {
    retry_after: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TelegramUpdate {
    pub update_id: i64,
    pub message: Option<TelegramMessage>,
    pub callback_query: Option<TelegramCallbackQuery>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApiError {
    pub status: u16,
    pub method: &'static str,
    pub retry_after_secs: Option<u64>,
}

impl ApiError {
    const fn new(status: u16, method: &'static str, retry_after_secs: Option<u64>) -> Self {
        Self {
            status,
            method,
            retry_after_secs,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenAiConfig {
    pub api_key: String,
    pub base_url: String,
    pub model: String,
    pub llms_txt_path: String,
}

fn lookup_or(lookup: &dyn Fn(&str) -> Option<String>, key: &str, default: &str) -> String {
    lookup(key)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| default.to_string())
}

impl OpenAiConfig {
    /// Builds the OpenAI configuration from an environment-like lookup.
    /// Returns `None` when `OPENAI_API_KEY` is missing or blank.
    pub fn from_lookup<F: Fn(&str) -> Option<String>>(lookup: &F) -> Option<Self> {
        Self::from_dyn_lookup(lookup)
    }

    fn from_dyn_lookup(lookup: &dyn Fn(&str) -> Option<String>) -> Option<Self> {
        let api_key = lookup("OPENAI_API_KEY")?.trim().to_string();
        if api_key.is_empty() {
            return None;
        }
        Some(Self {
            api_key,
            base_url: lookup_or(lookup, "OPENAI_BASE_URL", DEFAULT_OPENAI_BASE_URL)
                .trim_end_matches('/')
                .to_string(),
            model: lookup_or(lookup, "OPENAI_MODEL", DEFAULT_OPENAI_MODEL),
            llms_txt_path: lookup_or(lookup, "LLMS_TXT_PATH", DEFAULT_LLMS_TXT_PATH),
        })
    }
}

async fn parse_telegram_response<T: DeserializeOwned>(
    resp: reqwest::Response,
    method: &'static str,
) -> Result<T, ApiError> {
    let status = resp.status().as_u16();
    let parsed: TelegramResponse<T> = resp
        .json()
        .await
        .map_err(|_| ApiError::new(status, method, None))?;
    if !parsed.ok || status >= 400 {
        return Err(ApiError::new(
            status,
            method,
            parsed.parameters.and_then(|p| p.retry_after),
        ));
    }
    parsed.result.ok_or(ApiError::new(status, method, None))
}

/// Minimal Telegram Bot API client bound to one bot token and API base URL.
#[derive(Clone)]
pub struct Telegram {
    client: Client,
    base_url: String,
    token: String,
}

impl Telegram {
    pub fn new(client: Client, base_url: &str, token: &str) -> Self {
        Self {
            client,
            base_url: base_url.trim_end_matches('/').to_string(),
            token: token.to_string(),
        }
    }

    fn url(&self, method: &str) -> String {
        format!("{}/bot{}/{method}", self.base_url, self.token)
    }

    pub async fn call<T: DeserializeOwned>(
        &self,
        method: &'static str,
        body: &Value,
    ) -> Result<T, ApiError> {
        let resp = self
            .client
            .post(self.url(method))
            .json(body)
            .send()
            .await
            .map_err(|_| ApiError::new(0, method, None))?;
        parse_telegram_response(resp, method).await
    }

    pub async fn send_text(
        &self,
        chat_id: i64,
        text: &str,
        markup: ReplyMarkupKind,
    ) -> Result<(), ApiError> {
        let mut body = json!({
            "chat_id": chat_id,
            "text": text,
            "link_preview_options": { "is_disabled": true }
        });
        if let Some(reply_markup) = markup.to_telegram_json() {
            body["reply_markup"] = reply_markup;
        }
        let _: Value = self.call("sendMessage", &body).await?;
        Ok(())
    }

    pub async fn send_typing(&self, chat_id: i64) {
        let body = json!({ "chat_id": chat_id, "action": "typing" });
        let _: Result<Value, ApiError> = self.call("sendChatAction", &body).await;
    }

    pub async fn answer_callback_query(&self, callback_query_id: &str) -> Result<(), ApiError> {
        let body = json!({ "callback_query_id": callback_query_id });
        let _: Value = self.call("answerCallbackQuery", &body).await?;
        Ok(())
    }

    pub async fn send_pdf_guide(&self, chat_id: i64, pdf_path: &str) -> Result<(), ApiError> {
        if !Path::new(pdf_path).exists() {
            return self
                .send_text(chat_id, PDF_MISSING_REPLY, ReplyMarkupKind::HelpMenu)
                .await;
        }

        let bytes = fs::read(pdf_path).map_err(|_| ApiError::new(0, "readPdf", None))?;
        let doc_part = Part::bytes(bytes)
            .file_name(GUIDE_FILENAME)
            .mime_str("application/pdf")
            .expect("static PDF mime type is valid");

        let reply_markup = ReplyMarkupKind::GuideMenu
            .to_telegram_json()
            .unwrap_or(Value::Null);
        let form = Form::new()
            .text("chat_id", chat_id.to_string())
            .text("caption", GUIDE_CAPTION)
            .text("reply_markup", reply_markup.to_string())
            .part("document", doc_part);

        let resp = self
            .client
            .post(self.url("sendDocument"))
            .multipart(form)
            .send()
            .await
            .map_err(|_| ApiError::new(0, "sendDocument", None))?;
        let _: Value = parse_telegram_response(resp, "sendDocument").await?;
        Ok(())
    }
}

/// Finds catalog fragments for the prompt. The bot can answer without them.
async fn catalog_snippets(db: &Pool, question: &str) -> Vec<String> {
    query_catalog_snippets(db, question, 3)
        .await
        .unwrap_or_else(|err| {
            eprintln!("Failed to search the catalog: {err}");
            Vec::new()
        })
}

/// Calls the OpenAI-compatible chat completions endpoint. Errors carry the HTTP status
/// (`0` for transport failures).
pub async fn ask_openai(
    client: &Client,
    cfg: &OpenAiConfig,
    system_prompt: &str,
    history: &[ChatTurn],
    user_text: &str,
) -> Result<String, u16> {
    let body = build_openai_request_body(&cfg.model, system_prompt, history, user_text);
    let url = format!("{}/chat/completions", cfg.base_url);

    let resp = client
        .post(&url)
        .bearer_auth(&cfg.api_key)
        .json(&body)
        .send()
        .await
        .map_err(|_| 0_u16)?;

    let status = resp.status().as_u16();
    if !resp.status().is_success() {
        return Err(status);
    }

    let payload: Value = resp.json().await.map_err(|_| status)?;
    extract_openai_reply(&payload).ok_or(status)
}

/// Shared, cheaply cloneable runtime state.
#[derive(Clone)]
pub struct AppState {
    pub telegram: Telegram,
    pub ai_client: Client,
    pub pdf_path: String,
    pub openai: Option<OpenAiConfig>,
    pub knowledge: Arc<Mutex<KnowledgeCache>>,
    pub db: Pool,
    pub rate_limiter: Arc<Mutex<RateLimiter>>,
    pub ai_semaphore: Arc<Semaphore>,
}

impl AppState {
    pub fn new(
        telegram: Telegram,
        ai_client: Client,
        pdf_path: String,
        openai: Option<OpenAiConfig>,
        knowledge: KnowledgeCache,
        db: Pool,
        rate_limit_per_hour: usize,
    ) -> Self {
        Self {
            telegram,
            ai_client,
            pdf_path,
            openai,
            knowledge: Arc::new(Mutex::new(knowledge)),
            db,
            rate_limiter: Arc::new(Mutex::new(RateLimiter::new(rate_limit_per_hour))),
            ai_semaphore: Arc::new(Semaphore::new(MAX_CONCURRENT_OPENAI)),
        }
    }
}

/// Handles one free-text question: rate limiting, OpenAI call, history persistence
/// and delivery, with a friendly menu fallback on any failure.
pub async fn run_ai_request(state: AppState, chat_id: i64, user_text: String) {
    let Ok(_permit) = state.ai_semaphore.acquire().await else {
        return;
    };

    let allowed = state
        .rate_limiter
        .lock()
        .expect("rate limiter mutex poisoned")
        .check_and_record(chat_id, now_ms());
    if !allowed {
        let _ = state
            .telegram
            .send_text(chat_id, RATE_LIMIT_REPLY, ReplyMarkupKind::AiReplyMenu)
            .await;
        return;
    }

    let Some(cfg) = state.openai.as_ref() else {
        let _ = state
            .telegram
            .send_text(chat_id, HELP_REPLY, ReplyMarkupKind::HelpMenu)
            .await;
        return;
    };

    state.telegram.send_typing(chat_id).await;
    let history = get_chat_history(&state.db, chat_id)
        .await
        .unwrap_or_default();
    let snippets = catalog_snippets(&state.db, &user_text).await;
    let llms_context = state
        .knowledge
        .lock()
        .expect("knowledge mutex poisoned")
        .get()
        .to_string();

    let system_prompt = build_system_prompt(&llms_context, &snippets);

    match ask_openai(&state.ai_client, cfg, &system_prompt, &history, &user_text).await {
        Ok(reply) => {
            if let Err(err) =
                append_exchange(&state.db, chat_id, &user_text, &reply, now_ms()).await
            {
                eprintln!("Failed to store the chat history: {err}");
            }
            if let Err(err) = state
                .telegram
                .send_text(chat_id, &reply, ReplyMarkupKind::AiReplyMenu)
                .await
            {
                eprintln!(
                    "Failed to deliver OpenAI reply via {} (HTTP {}).",
                    err.method, err.status
                );
            }
        }
        Err(status) => {
            eprintln!("OpenAI chat completions failed (HTTP {status}). Falling back to menu.");
            let _ = state
                .telegram
                .send_text(chat_id, HELP_REPLY, ReplyMarkupKind::HelpMenu)
                .await;
        }
    }
}

/// Executes a bot action. AI requests run concurrently and their task handle is returned.
pub async fn dispatch_action(state: &AppState, action: BotAction) -> Option<JoinHandle<()>> {
    match action {
        BotAction::SendGuide(chat_id) => {
            if let Err(err) = state
                .telegram
                .send_pdf_guide(chat_id, &state.pdf_path)
                .await
            {
                eprintln!(
                    "Failed to deliver PDF guide via {} (HTTP {}).",
                    err.method, err.status
                );
            }
            None
        }
        BotAction::SendText {
            chat_id,
            text,
            markup,
        } => {
            if let Err(err) = state.telegram.send_text(chat_id, text, markup).await {
                eprintln!(
                    "Failed to deliver command reply via {} (HTTP {}).",
                    err.method, err.status
                );
            }
            None
        }
        BotAction::AskOpenAi { chat_id, user_text } => {
            let task_state = state.clone();
            Some(tokio::spawn(run_ai_request(task_state, chat_id, user_text)))
        }
    }
}

enum UpdatePart {
    Callback(TelegramCallbackQuery),
    Message(TelegramMessage),
}

/// Acknowledge callbacks first, then update the database and dispatch the action.
pub async fn process_update(state: &AppState, update: TelegramUpdate) -> Vec<JoinHandle<()>> {
    let parts = [
        update.callback_query.map(UpdatePart::Callback),
        update.message.map(UpdatePart::Message),
    ];
    let mut handles = Vec::new();
    for part in parts.into_iter().flatten() {
        if let UpdatePart::Callback(callback) = &part {
            let _ = state.telegram.answer_callback_query(&callback.id).await;
        }
        let (kind, result) = match part {
            UpdatePart::Callback(query) => (
                "callback",
                handle_callback(&state.db, &query, now_ms()).await,
            ),
            UpdatePart::Message(message) => (
                "message",
                handle_message(&state.db, &message, now_ms()).await,
            ),
        };
        match result {
            Ok(Some(action)) => handles.extend(dispatch_action(state, action).await),
            Ok(None) => {}
            Err(err) => eprintln!("Failed to process Telegram {kind}: {err}"),
        }
    }
    handles
}

/// Delivers all due warmup messages with 50 ms pacing, honouring 403 (stop) and 429 (backoff).
pub async fn flush_warmup(state: &AppState, current_ms: i64) {
    let items = match get_due_warmup_messages(&state.db, current_ms).await {
        Ok(items) => items,
        Err(err) => {
            eprintln!("Failed to query due warmup messages: {err}");
            return;
        }
    };

    for item in items {
        match state
            .telegram
            .send_text(
                item.chat_id,
                item.text,
                ReplyMarkupKind::WarmupDay(item.day),
            )
            .await
        {
            Ok(()) => {
                if let Err(err) = mark_step_sent(&state.db, item.chat_id, item.day, now_ms()).await
                {
                    eprintln!("Failed to mark day {} sent: {err}", item.day);
                }
            }
            Err(err) => {
                if err.status == 403 {
                    let _ = stop_subscriber(&state.db, item.chat_id).await;
                } else if err.status == 429 {
                    let wait_secs = err.retry_after_secs.unwrap_or(2).min(60);
                    tokio::time::sleep(Duration::from_secs(wait_secs)).await;
                }
                eprintln!(
                    "Failed to deliver day {} of the series via {} (HTTP {}).",
                    item.day, err.method, err.status
                );
            }
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Long-polling loop. Returns the last processed update offset once `shutdown` resolves.
pub async fn run_polling<S: Future<Output = ()>>(state: AppState, offset: i64, shutdown: S) -> i64 {
    run_polling_boxed(state, offset, Box::pin(shutdown)).await
}

async fn run_polling_boxed(
    state: AppState,
    mut offset: i64,
    mut shutdown: Pin<Box<dyn Future<Output = ()> + '_>>,
) -> i64 {
    let mut next_flush_at_ms: i64 = 0;

    loop {
        let updates_body = json!({
            "offset": offset,
            "timeout": 25,
            "limit": MAX_UPDATES,
            "allowed_updates": ["message", "callback_query"]
        });

        let updates: Vec<TelegramUpdate> = tokio::select! {
            () = &mut shutdown => break,
            res = state.telegram.call("getUpdates", &updates_body) => match res {
                Ok(list) => list,
                Err(err) => {
                    let wait_secs = err.retry_after_secs.unwrap_or(3).min(60);
                    eprintln!("Telegram {} failed (HTTP {}). Retrying in {wait_secs}s.", err.method, err.status);
                    tokio::select! {
                        () = &mut shutdown => break,
                        () = tokio::time::sleep(Duration::from_secs(wait_secs)) => continue,
                    }
                }
            },
        };

        let updates_len = updates.len();
        let prev_offset = offset;
        for update in updates {
            offset = update.update_id + 1;
            process_update(&state, update).await;
        }

        if offset != prev_offset
            && let Err(err) = save_bot_offset(&state.db, offset).await
        {
            eprintln!("Failed to persist update offset {offset}: {err}");
        }

        let current_ms = now_ms();
        if updates_len < MAX_UPDATES && current_ms >= next_flush_at_ms {
            flush_warmup(&state, current_ms).await;
            next_flush_at_ms = now_ms().saturating_add(FLUSH_INTERVAL_MS as i64);
        }
    }

    eprintln!("olga-telegram-bot (Rust) shutting down cleanly.");
    offset
}

fn http_client(timeout_secs: u64) -> Client {
    Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .unwrap_or_default()
}

fn open_db(lookup: &dyn Fn(&str) -> Option<String>) -> Result<Pool, String> {
    let url = lookup("DATABASE_URL")
        .filter(|url| !url.trim().is_empty())
        .ok_or("DATABASE_URL environment variable is required")?;
    connect(&url).map_err(|err| format!("DATABASE_URL is not valid: {err}"))
}

/// Creates missing tables and returns the saved Telegram update offset.
async fn prepare_db(db: &Pool) -> DbResult<i64> {
    create_tables(db).await?;
    load_bot_offset(db).await
}

/// CLI entry point. Returns the process exit code.
///
/// * `--ask <question>` — one-shot OpenAI answer printed to stdout (used by live E2E checks).
/// * no arguments — runs the Telegram long-polling bot until `shutdown` resolves.
pub async fn run_cli<F, S>(args: Vec<String>, lookup: F, shutdown: S) -> i32
where
    F: Fn(&str) -> Option<String>,
    S: Future<Output = ()>,
{
    run_cli_boxed(args, &lookup, Box::pin(shutdown)).await
}

async fn run_cli_boxed(
    args: Vec<String>,
    lookup: &dyn Fn(&str) -> Option<String>,
    shutdown: Pin<Box<dyn Future<Output = ()> + '_>>,
) -> i32 {
    let openai_cfg = OpenAiConfig::from_dyn_lookup(lookup);
    let llms_path = openai_cfg.as_ref().map_or_else(
        || DEFAULT_LLMS_TXT_PATH.to_string(),
        |c| c.llms_txt_path.clone(),
    );
    let mut knowledge_cache = KnowledgeCache::new(llms_path);
    let initial_llms_len = knowledge_cache.get().chars().count();
    let ai_client = http_client(25);

    if args.first().is_some_and(|flag| flag == "--ask") {
        let question = args[1..].join(" ");
        if question.trim().is_empty() {
            eprintln!("Usage: olga-telegram-bot --ask <question>");
            return 2;
        }
        let Some(cfg) = openai_cfg.as_ref() else {
            eprintln!("OPENAI_API_KEY environment variable is required for --ask");
            return 1;
        };
        let snippets = match open_db(lookup) {
            Ok(db) => catalog_snippets(&db, &question).await,
            Err(message) => {
                eprintln!("Answering without the catalog: {message}");
                Vec::new()
            }
        };
        let system_prompt = build_system_prompt(knowledge_cache.get(), &snippets);
        return match ask_openai(&ai_client, cfg, &system_prompt, &[], &question).await {
            Ok(reply) => {
                println!("{reply}");
                0
            }
            Err(status) => {
                eprintln!("OpenAI --ask failed (HTTP {status})");
                1
            }
        };
    }

    let Some(token) = lookup("TELEGRAM_BOT_TOKEN").filter(|v| !v.trim().is_empty()) else {
        eprintln!("TELEGRAM_BOT_TOKEN environment variable is required");
        return 1;
    };
    let pdf_path = lookup_or(lookup, "GUIDE_PDF_PATH", DEFAULT_PDF_PATH);
    let api_base = lookup_or(lookup, "TELEGRAM_API_BASE", DEFAULT_TELEGRAM_API_BASE);

    let db = match open_db(lookup) {
        Ok(db) => db,
        Err(message) => {
            eprintln!("{message}");
            return 1;
        }
    };
    let offset = match prepare_db(&db).await {
        Ok(offset) => offset,
        Err(err) => {
            eprintln!("Failed to prepare the PostgreSQL database: {err}");
            return 1;
        }
    };

    match openai_cfg.as_ref() {
        Some(cfg) => eprintln!(
            "olga-telegram-bot (Rust) started; pdf={pdf_path}, offset={offset}, openai=enabled, model={}, llms_chars={initial_llms_len}",
            cfg.model
        ),
        None => eprintln!(
            "olga-telegram-bot (Rust) started; pdf={pdf_path}, offset={offset}, openai=disabled"
        ),
    }

    let state = AppState::new(
        Telegram::new(http_client(40), &api_base, &token),
        ai_client,
        pdf_path,
        openai_cfg,
        knowledge_cache,
        db,
        DEFAULT_RATE_LIMIT_PER_HOUR,
    );
    run_polling_boxed(state, offset, shutdown).await;
    0
}
