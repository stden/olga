use crate::db::{DbResult, clear_chat_history, register_subscriber, stop_subscriber};
use deadpool_postgres::Pool;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

pub mod app;
pub mod db;

pub const PUBLIC_URL: &str = "http://osancara.com";
include!(concat!(env!("OUT_DIR"), "/bot_copy.rs"));
pub const BODY_TEST_URL: &str = "http://osancara.com/test-sistemy-tela/";
pub const COURSES_URL: &str = "http://osancara.com/courses/";
pub const GUIDE_FILENAME: &str = "5-ezhednevnyh-praktik.pdf";
pub const DEFAULT_PDF_PATH: &str = "/srv/olga/guides/5-ezhednevnyh-praktik.pdf";
pub const DEFAULT_OPENAI_BASE_URL: &str = "https://api.openai.com/v1";
pub const DEFAULT_OPENAI_MODEL: &str = "gpt-4.1-mini";
pub const DEFAULT_LLMS_TXT_PATH: &str = "/srv/olga/llms.txt";
pub const DAY_MS: i64 = 24 * 60 * 60 * 1000;
pub const HOUR_MS: i64 = 60 * 60 * 1000;
pub const FLUSH_INTERVAL_MS: u64 = 15 * 60 * 1000;
pub const MAX_UPDATES: usize = 100;
pub const LAST_DAY: i64 = 7;
pub const MAX_HISTORY_MESSAGES: i64 = 8;
pub const CATALOG_EXCERPT_CHARS: usize = 360;
pub const MAX_USER_INPUT_CHARS: usize = 1500;
pub const MAX_OPENAI_REPLY_CHARS: usize = 3800;
pub const MAX_LLMS_CONTEXT_CHARS: usize = 24_000;
pub const DEFAULT_RATE_LIMIT_PER_HOUR: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WarmupStep {
    pub day: i64,
    pub text: &'static str,
}

pub const WARMUP_SCHEDULE: [WarmupStep; 7] = [
    WarmupStep {
        day: 1,
        text: WARMUP_1,
    },
    WarmupStep {
        day: 2,
        text: WARMUP_2,
    },
    WarmupStep {
        day: 3,
        text: WARMUP_3,
    },
    WarmupStep {
        day: 4,
        text: WARMUP_4,
    },
    WarmupStep {
        day: 5,
        text: WARMUP_5,
    },
    WarmupStep {
        day: 6,
        text: WARMUP_6,
    },
    WarmupStep {
        day: 7,
        text: WARMUP_7,
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeriesStatus {
    Started,
    Active,
    Completed,
}

impl SeriesStatus {
    pub const fn reply_text(self) -> &'static str {
        match self {
            SeriesStatus::Started => SERIES_STARTED,
            SeriesStatus::Active => SERIES_ACTIVE,
            SeriesStatus::Completed => SERIES_COMPLETED,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyMarkupKind {
    None,
    GuideMenu,
    WarmupDay(i64),
    TestMenu,
    HelpMenu,
    AiReplyMenu,
}

impl ReplyMarkupKind {
    pub fn to_telegram_json(self) -> Option<Value> {
        match self {
            ReplyMarkupKind::None => None,
            ReplyMarkupKind::GuideMenu => Some(json!({
                "inline_keyboard": [
                    [{ "text": BUTTON_START_SERIES, "callback_data": "series" }],
                    [
                        { "text": BUTTON_BODY_TEST, "url": BODY_TEST_URL },
                        { "text": BUTTON_CONTACT, "url": AUTHOR_TELEGRAM_URL }
                    ]
                ]
            })),
            ReplyMarkupKind::WarmupDay(day) if day < LAST_DAY => Some(json!({
                "inline_keyboard": [
                    [{ "text": BUTTON_PAUSE, "callback_data": "stop" }]
                ]
            })),
            ReplyMarkupKind::WarmupDay(_) => Some(json!({
                "inline_keyboard": [
                    [
                        { "text": BUTTON_COURSES, "url": COURSES_URL },
                        { "text": BUTTON_CONTACT, "url": AUTHOR_TELEGRAM_URL }
                    ]
                ]
            })),
            ReplyMarkupKind::TestMenu => Some(json!({
                "inline_keyboard": [
                    [{ "text": BUTTON_VISIT_TEST, "url": BODY_TEST_URL }],
                    [{ "text": BUTTON_CONTACT, "url": AUTHOR_TELEGRAM_URL }]
                ]
            })),
            ReplyMarkupKind::HelpMenu => Some(json!({
                "inline_keyboard": [
                    [
                        { "text": BUTTON_GET_GUIDE, "callback_data": "guide" },
                        { "text": BUTTON_SERIES, "callback_data": "series" }
                    ],
                    [
                        { "text": BUTTON_BODY_TEST, "url": BODY_TEST_URL },
                        { "text": BUTTON_CONTACT, "url": AUTHOR_TELEGRAM_URL }
                    ]
                ]
            })),
            ReplyMarkupKind::AiReplyMenu => Some(json!({
                "inline_keyboard": [
                    [
                        { "text": BUTTON_BODY_TEST, "url": BODY_TEST_URL },
                        { "text": BUTTON_CONTACT, "url": AUTHOR_TELEGRAM_URL }
                    ]
                ]
            })),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DueWarmupMessage {
    pub chat_id: i64,
    pub day: i64,
    pub text: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatTurn {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BotAction {
    SendGuide(i64),
    SendText {
        chat_id: i64,
        text: &'static str,
        markup: ReplyMarkupKind,
    },
    AskOpenAi {
        chat_id: i64,
        user_text: String,
    },
}

#[derive(Debug, Clone, Deserialize)]
pub struct TelegramChat {
    pub id: i64,
    #[serde(rename = "type")]
    pub chat_type: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TelegramMessage {
    pub chat: TelegramChat,
    pub text: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TelegramCallbackQuery {
    pub id: String,
    pub data: Option<String>,
    pub message: Option<TelegramMessage>,
}

#[derive(Debug, Default)]
pub struct RateLimiter {
    max_per_hour: usize,
    hits: HashMap<i64, Vec<i64>>,
}

impl RateLimiter {
    pub fn new(max_per_hour: usize) -> Self {
        Self {
            max_per_hour,
            hits: HashMap::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.hits.len()
    }

    pub fn is_empty(&self) -> bool {
        self.hits.is_empty()
    }

    pub fn check_and_record(&mut self, chat_id: i64, now: i64) -> bool {
        let cutoff = now.saturating_sub(HOUR_MS);
        if self.hits.len() > 256 {
            self.hits.retain(|_, list| {
                list.retain(|&ts| ts > cutoff);
                !list.is_empty()
            });
        }
        let entry = self.hits.entry(chat_id).or_default();
        entry.retain(|&ts| ts > cutoff);
        if entry.len() >= self.max_per_hour {
            return false;
        }
        entry.push(now);
        true
    }
}

#[derive(Debug, Default)]
pub struct KnowledgeCache {
    path: String,
    stamp: Option<(Option<SystemTime>, u64)>,
    content: String,
}

impl KnowledgeCache {
    pub fn new(path: impl Into<String>) -> Self {
        let path_str = path.into();
        let mut cache = Self {
            path: path_str,
            stamp: None,
            content: String::new(),
        };
        cache.refresh();
        cache
    }

    pub fn refresh(&mut self) -> &str {
        match fs::metadata(&self.path) {
            Ok(meta) => {
                let next_stamp = Some((meta.modified().ok(), meta.len()));
                if next_stamp != self.stamp {
                    self.content = load_knowledge_context(&self.path);
                    self.stamp = next_stamp;
                }
            }
            Err(_) => {
                if self.stamp.is_some() || !self.content.is_empty() {
                    self.stamp = None;
                    self.content.clear();
                }
            }
        }
        &self.content
    }

    pub fn get(&mut self) -> &str {
        self.refresh()
    }
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

pub fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    text.chars().take(max_chars).collect()
}

pub fn load_knowledge_context(llms_path: &str) -> String {
    match fs::read_to_string(llms_path) {
        Ok(raw) => truncate_chars(raw.trim(), MAX_LLMS_CONTEXT_CHARS),
        Err(_) => String::new(),
    }
}

fn extract_query_terms(query: &str) -> Vec<String> {
    let mut terms = Vec::new();
    for raw in query.split(|c: char| !c.is_alphanumeric()) {
        let lower = raw.to_lowercase();
        let count = lower.chars().count();
        if count >= 3 {
            terms.push(lower.clone());
            if count >= 6 {
                let stem: String = lower.chars().take(5).collect();
                terms.push(stem);
            }
        }
        if terms.len() >= 10 {
            break;
        }
    }
    terms
}

pub fn build_system_prompt(llms_summary: &str, snippets: &[String]) -> String {
    let snippets_block = if snippets.is_empty() {
        "Дополнительных фрагментов из базы по этому запросу не найдено — опирайся на основной справочник курса ниже.".to_string()
    } else {
        snippets.join("\n")
    };

    format!(
        "Ты — бережный, тёплый помощник пространства {AUTHOR_GENITIVE} на сайте {PUBLIC_URL}.\n\
Отвечай в живом, душевном, поддерживающем стиле {AUTHOR_GENITIVE}:\n\
- Говори тепло и на равных («родные сердца ❤️», «дорогие друзья», «родные»), без сухого канцелярита и без давления.\n\
- Помогай человеку снять напряжение и «избыточный потенциал»: поддерживай право двигаться в своём темпе, напоминай замечать ощущения в теле и дыхании («дайте себе немного отдохнуть ❤️», «всё получится»).\n\
- Уместно используй любимые символы {AUTHOR_FIRST_GENITIVE} (❤️, 🙏, 💥, ✨, ☺️) и короткие «дышащие» абзацы. Заканчивай тёплой короткой поддержкой (например, «Обнимаю всем сердцем 🙏❤️» или «С Любовью ❤️»).\n\
- Пиши обычным чистым текстом БЕЗ Markdown-символов (`**`, `###`, `[текст](url)`): ссылки давай прямо в виде {PUBLIC_URL}/..., длина ответа — 2–4 коротких абзаца (до 1100 символов).\n\
- Отвечай на русском языке (или на языке вопроса, если обратились на другом языке).\n\n\
Строгая опора на факты и границы (YMYL):\n\
1. Используй ТОЛЬКО факты и ссылки из базы знаний ниже. Никогда не придумывай несуществующие уроки, URL, цены или расписание.\n\
2. Никаких медицинских диагнозов и обещаний лечения («вылечит», «исцелит болезнь», «заменяет врача»). Все практики и инициации {AUTHOR_FIRST_GENITIVE} носят информационно-образовательный характер, развивают внимание к телу и поддерживают внутренний ресурс. При острых симптомах или болезнях бережно напомни обратиться к врачу.\n\
3. Если вопрос касается оплаты, индивидуального участия, расписания ближайшего эфира или личной ситуации — с теплом предложи написать лично {AUTHOR_FIRST_DATIVE} в Telegram: {AUTHOR_TELEGRAM_URL}.\n\
4. При запросе по самочувствию («где напряжение?», «с чего начать?») предложи релевантный урок/практику с сайта и короткий тест 7 систем тела: {BODY_TEST_URL}.\n\n\
РЕЛЕВАНТНЫЕ ФРАГМЕНТЫ ИЗ БАЗЫ КАТАЛОГА:\n{snippets_block}\n\n\
ОБЩИЙ СПРАВОЧНИК САЙТА (llms.txt):\n{llms_summary}"
    )
}

pub fn build_openai_request_body(
    model: &str,
    system_prompt: &str,
    history: &[ChatTurn],
    user_text: &str,
) -> Value {
    let mut messages = Vec::with_capacity(history.len() + 2);
    messages.push(json!({ "role": "system", "content": system_prompt }));
    for turn in history {
        messages.push(json!({ "role": turn.role, "content": turn.content }));
    }
    messages.push(json!({ "role": "user", "content": user_text }));

    let mut body = json!({
        "model": model,
        "messages": messages,
        "max_completion_tokens": 550,
    });

    let reasoning_family = model.starts_with("gpt-5")
        || model.starts_with("o1")
        || model.starts_with("o3")
        || model.starts_with("o4");
    if !reasoning_family {
        body["temperature"] = json!(0.7);
    }

    body
}

fn replace_markdown_links(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(open_bracket) = rest.find('[') {
        out.push_str(&rest[..open_bracket]);
        let after_bracket = &rest[open_bracket + 1..];
        if let Some(close_bracket) = after_bracket.find("](") {
            let label = &after_bracket[..close_bracket];
            let after_paren = &after_bracket[close_bracket + 2..];
            if let Some(close_paren) = after_paren.find(')') {
                let target = after_paren[..close_paren].trim();
                if target.starts_with("https://") || target.starts_with("http://") {
                    if !label.trim().is_empty() && label.trim() != target {
                        out.push_str(label.trim());
                        out.push(' ');
                    }
                    out.push_str(target);
                    rest = &after_paren[close_paren + 1..];
                    continue;
                }
            }
        }
        out.push('[');
        rest = after_bracket;
    }
    out.push_str(rest);
    out
}

pub fn sanitize_openai_reply(raw: &str) -> String {
    let unlinked = replace_markdown_links(raw)
        .replace("**", "")
        .replace("__", "")
        .replace('`', "");

    let mut lines = Vec::new();
    for line in unlinked.lines() {
        let trimmed = line.trim_start();
        let stripped = trimmed.trim_start_matches('#').trim_start();
        let clean_line = if trimmed.starts_with('#') {
            stripped
        } else {
            line.trim_end()
        };
        lines.push(clean_line.to_string());
    }
    let cleaned = lines.join("\n").trim().to_string();
    let lower = cleaned.to_lowercase();
    for forbidden in [
        "вылечит",
        "исцелит от рака",
        "заменяет врача",
        "заменит врача",
    ] {
        if lower.contains(forbidden) {
            return HELP_REPLY.to_string();
        }
    }
    truncate_chars(&cleaned, MAX_OPENAI_REPLY_CHARS)
}

pub fn extract_openai_reply(resp: &Value) -> Option<String> {
    let raw = resp
        .get("choices")?
        .get(0)?
        .get("message")?
        .get("content")?
        .as_str()?
        .trim();
    if raw.is_empty() {
        return None;
    }
    let clean = sanitize_openai_reply(raw);
    if clean.is_empty() { None } else { Some(clean) }
}

pub fn parse_command(text: &str) -> &str {
    let trimmed = text.trim();
    match trimmed.find(|c: char| c.is_whitespace() || c == '@') {
        Some(idx) => &trimmed[..idx],
        None => trimmed,
    }
}

async fn execute_command(
    db: &Pool,
    chat_id: i64,
    command: &str,
    raw_text: &str,
    now: i64,
    allow_ai: bool,
) -> DbResult<Option<BotAction>> {
    match command {
        "/start" | "/guide" | "guide" => Ok(Some(BotAction::SendGuide(chat_id))),
        "/series" | "series" => {
            let status = register_subscriber(db, chat_id, now).await?;
            Ok(Some(BotAction::SendText {
                chat_id,
                text: status.reply_text(),
                markup: match status {
                    SeriesStatus::Started | SeriesStatus::Active => ReplyMarkupKind::TestMenu,
                    SeriesStatus::Completed => ReplyMarkupKind::HelpMenu,
                },
            }))
        }
        "/stop" | "stop" => {
            stop_subscriber(db, chat_id).await?;
            Ok(Some(BotAction::SendText {
                chat_id,
                text: STOP_REPLY,
                markup: ReplyMarkupKind::HelpMenu,
            }))
        }
        "/test" | "test" => Ok(Some(BotAction::SendText {
            chat_id,
            text: TEST_REPLY,
            markup: ReplyMarkupKind::TestMenu,
        })),
        "/help" => Ok(Some(BotAction::SendText {
            chat_id,
            text: HELP_REPLY,
            markup: ReplyMarkupKind::HelpMenu,
        })),
        "/reset" => {
            clear_chat_history(db, chat_id).await?;
            Ok(Some(BotAction::SendText {
                chat_id,
                text: RESET_REPLY,
                markup: ReplyMarkupKind::HelpMenu,
            }))
        }
        _ if allow_ai => Ok(Some(BotAction::AskOpenAi {
            chat_id,
            user_text: truncate_chars(raw_text.trim(), MAX_USER_INPUT_CHARS),
        })),
        _ => Ok(None),
    }
}

pub async fn handle_message(
    db: &Pool,
    message: &TelegramMessage,
    now: i64,
) -> DbResult<Option<BotAction>> {
    if message.chat.chat_type != "private" {
        return Ok(None);
    }

    let chat_id = message.chat.id;
    let raw_text = message.text.as_deref().unwrap_or("");
    let command = parse_command(raw_text);
    execute_command(
        db,
        chat_id,
        command,
        raw_text,
        now,
        !raw_text.trim().is_empty(),
    )
    .await
}

pub async fn handle_callback(
    db: &Pool,
    callback: &TelegramCallbackQuery,
    now: i64,
) -> DbResult<Option<BotAction>> {
    let Some(msg) = callback.message.as_ref() else {
        return Ok(None);
    };
    if msg.chat.chat_type != "private" {
        return Ok(None);
    }
    let data = callback.data.as_deref().unwrap_or("").trim();
    if data.is_empty() {
        return Ok(None);
    }
    execute_command(db, msg.chat.id, data, data, now, false).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

    struct TempDir {
        dir: PathBuf,
    }

    impl TempDir {
        fn new() -> Self {
            let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "olga-telegram-rs-test-{}-{seq}",
                std::process::id()
            ));
            fs::create_dir_all(&dir).expect("create temp test dir");
            Self { dir }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn replies_and_buttons_use_catalog_contacts() {
        let contact = AUTHOR_TELEGRAM_URL;
        let contact_name = AUTHOR_FIRST_DATIVE;
        let button = ReplyMarkupKind::GuideMenu.to_telegram_json().unwrap();
        assert_eq!(button["inline_keyboard"][1][1]["url"], contact);
        assert!(
            button["inline_keyboard"][1][1]["text"]
                .as_str()
                .unwrap()
                .contains(contact_name)
        );
        assert!(RATE_LIMIT_REPLY.contains(contact_name));
        for reply in [PDF_MISSING_REPLY, RATE_LIMIT_REPLY, WARMUP_SCHEDULE[6].text] {
            assert!(reply.contains(contact));
        }
        let prompt = build_system_prompt("", &[]);
        assert!(prompt.contains(contact));
        assert!(prompt.contains(contact_name));
    }

    #[test]
    fn ymyl_and_schedule_sanity() {
        assert_eq!(WARMUP_SCHEDULE.len(), 7);
        for (idx, step) in WARMUP_SCHEDULE.iter().enumerate() {
            assert_eq!(step.day, i64::try_from(idx + 1).unwrap());
            let lower = step.text.to_lowercase();
            assert!(!lower.contains("вылечит"));
            assert!(!lower.contains("исцелит от рака"));
        }
        assert!(GUIDE_CAPTION.chars().count() <= 1024);
        for txt in [
            GUIDE_CAPTION,
            STOP_REPLY,
            TEST_REPLY,
            HELP_REPLY,
            RESET_REPLY,
            RATE_LIMIT_REPLY,
            SeriesStatus::Started.reply_text(),
            SeriesStatus::Active.reply_text(),
            SeriesStatus::Completed.reply_text(),
        ] {
            let lower = txt.to_lowercase();
            assert!(!lower.contains("вылечит"));
            assert!(!lower.contains("заменяет врача"));
        }
        assert!(ReplyMarkupKind::GuideMenu.to_telegram_json().is_some());
        assert!(ReplyMarkupKind::WarmupDay(1).to_telegram_json().is_some());
        assert!(ReplyMarkupKind::WarmupDay(7).to_telegram_json().is_some());
        assert!(ReplyMarkupKind::HelpMenu.to_telegram_json().is_some());
        assert!(ReplyMarkupKind::AiReplyMenu.to_telegram_json().is_some());
    }

    #[test]
    fn openai_request_sanitize_rate_limiter_pruning_and_knowledge_reload() {
        let history = vec![ChatTurn {
            role: "user".to_string(),
            content: "Привет".to_string(),
        }];
        let req_41 = build_openai_request_body("gpt-4.1-mini", "sys", &history, "вопрос");
        assert_eq!(req_41["model"], "gpt-4.1-mini");
        assert_eq!(req_41["temperature"], 0.7);
        assert_eq!(req_41["messages"].as_array().unwrap().len(), 3);

        let req_5 = build_openai_request_body("gpt-5-mini", "sys", &history, "вопрос");
        assert!(req_5.get("temperature").is_none());

        let mock_resp = json!({
            "choices": [{
                "message": { "role": "assistant", "content": "## Заголовок\n**Обнимаю** всем сердцем [урок 3](http://osancara.com/lessons/energeticheskie-tsentry/) 🙏❤️" }
            }]
        });
        let extracted = extract_openai_reply(&mock_resp).unwrap();
        assert!(!extracted.contains("**"));
        assert!(!extracted.contains("##"));
        assert!(!extracted.contains("[урок 3]("));
        assert!(extracted.contains("Заголовок"));
        assert!(extracted.contains("урок 3 http://osancara.com/lessons/energeticheskie-tsentry/"));

        assert_eq!(
            sanitize_openai_reply("Эта практика вылечит всё!"),
            HELP_REPLY
        );

        let mut rl = RateLimiter::new(2);
        let t0 = 1_796_820_000_000_i64;
        for uid in 1..=260_i64 {
            assert!(rl.check_and_record(uid, t0));
        }
        assert!(rl.check_and_record(999, t0 + HOUR_MS + 10));
        assert_eq!(rl.len(), 1);
        assert!(!rl.is_empty());

        let tmp = TempDir::new();
        let llms_path = tmp.dir.join("llms_live.txt");
        fs::write(&llms_path, "Первая версия").unwrap();
        let mut kc = KnowledgeCache::new(llms_path.to_string_lossy());
        assert_eq!(kc.get(), "Первая версия");
        fs::write(&llms_path, "Вторая обновлённая версия").unwrap();
        assert_eq!(kc.get(), "Вторая обновлённая версия");
        fs::remove_file(&llms_path).unwrap();
        assert_eq!(kc.get(), "");
    }

    #[test]
    fn coverage_edge_cases_across_helpers_and_fallbacks() {
        assert!(ReplyMarkupKind::None.to_telegram_json().is_none());
        assert!(ReplyMarkupKind::TestMenu.to_telegram_json().is_some());
        assert!(now_ms() > 0);
        assert_eq!(truncate_chars("абвгде", 3), "абв");

        let tmp = TempDir::new();

        let llms_file = tmp.dir.join("llms.txt");
        fs::write(&llms_file, "  База знаний автора  ").unwrap();
        assert_eq!(
            load_knowledge_context(&llms_file.to_string_lossy()),
            "База знаний автора"
        );
        assert_eq!(
            load_knowledge_context(&tmp.dir.join("missing.txt").to_string_lossy()),
            ""
        );

        let prompt_empty = build_system_prompt("CTX", &[]);
        assert!(prompt_empty.contains("Дополнительных фрагментов"));
        let prompt_hits = build_system_prompt("CTX", &["- Урок 1".to_string()]);
        assert!(prompt_hits.contains("- Урок 1"));
        assert!(extract_openai_reply(&json!({})).is_none());
        assert!(
            extract_openai_reply(&json!({"choices":[{"message":{"content":"   "}}]})).is_none()
        );
    }

    #[test]
    fn exhaustive_lib_branch_and_error_coverage() {
        let tmp = TempDir::new();

        // 1. RateLimiter: empty, same-user retention/expiry/limit, and >256 active+expired pruning
        let mut rl = RateLimiter::new(2);
        assert!(rl.is_empty());
        let t0 = 1_796_820_000_000_i64;
        assert!(rl.check_and_record(42, t0));
        assert!(rl.check_and_record(42, t0 + 1_000));
        assert!(!rl.check_and_record(42, t0 + 2_000));
        assert!(rl.check_and_record(42, t0 + HOUR_MS + 500));
        assert!(!rl.check_and_record(42, t0 + HOUR_MS + 700));

        for uid in 1_000..=1_260_i64 {
            assert!(rl.check_and_record(uid, t0));
        }
        assert!(rl.check_and_record(1_000, t0 + HOUR_MS + 10));
        assert!(rl.check_and_record(2_000, t0 + HOUR_MS + 20));

        // 2. KnowledgeCache: missing initial path, unchanged stamp cache hit, repeated missing refresh
        let missing_llms = tmp.dir.join("does_not_exist.txt");
        let mut empty_kc = KnowledgeCache::new(missing_llms.to_string_lossy());
        assert_eq!(empty_kc.get(), "");
        assert_eq!(empty_kc.refresh(), "");

        let live_llms = tmp.dir.join("cached_llms.txt");
        fs::write(&live_llms, "Стабильный текст").unwrap();
        let mut cached_kc = KnowledgeCache::new(live_llms.to_string_lossy());
        assert_eq!(cached_kc.get(), "Стабильный текст");
        assert_eq!(cached_kc.get(), "Стабильный текст");
        fs::remove_file(&live_llms).unwrap();
        assert_eq!(cached_kc.get(), "");
        assert_eq!(cached_kc.get(), "");

        // 3. Reasoning model families, markdown link edge cases, YMYL filters, and OpenAI extraction branches
        for model in ["o1-mini", "o3-mini", "o4-mini"] {
            let body = build_openai_request_body(model, "sys", &[], "hi");
            assert!(body.get("temperature").is_none());
        }

        let md_edges = concat!(
            "[http://osancara.com](http://osancara.com) ",
            "[   ](http://osancara.com/faq/) ",
            "[почта](mailto:info@example.com) ",
            "[незакрытая](http://osancara.com ",
            "[просто скобки] __акцент__ `код`   \n",
            "   # Заголовок первого уровня   "
        );
        let cleaned_md = sanitize_openai_reply(md_edges);
        assert!(cleaned_md.contains("http://osancara.com http://osancara.com/faq/"));
        assert!(cleaned_md.contains("[почта](mailto:info@example.com)"));
        assert!(cleaned_md.contains("[незакрытая](http://osancara.com"));
        assert!(cleaned_md.contains("[просто скобки] акцент код"));
        assert!(cleaned_md.contains("\nЗаголовок первого уровня"));

        for forbidden in [
            "Это исцелит от рака быстро",
            "Практика заменяет врача",
            "Курс заменит врача",
        ] {
            assert_eq!(sanitize_openai_reply(forbidden), HELP_REPLY);
        }

        assert!(extract_openai_reply(&json!({"choices": []})).is_none());
        assert!(extract_openai_reply(&json!({"choices": [{}]})).is_none());
        assert!(extract_openai_reply(&json!({"choices": [{"message": {}}]})).is_none());
        assert!(
            extract_openai_reply(&json!({"choices": [{"message": {"content": null}}]})).is_none()
        );
        assert!(
            extract_openai_reply(&json!({"choices": [{"message": {"content": "**###**"}}]}))
                .is_none()
        );
    }
}
