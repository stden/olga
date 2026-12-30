//! PostgreSQL storage: subscribers, chat history and the polling offset belong to the bot;
//! `search_documents` is filled by `npm run db:seed` and only read here.
//! The connection's `search_path` selects the schemas.

use crate::{
    CATALOG_EXCERPT_CHARS, ChatTurn, DAY_MS, DueWarmupMessage, LAST_DAY, MAX_HISTORY_MESSAGES,
    SeriesStatus, WARMUP_SCHEDULE, extract_query_terms, truncate_chars,
};
use deadpool_postgres::{Manager, Pool};
use std::time::Duration;
use tokio_postgres::{Config, NoTls};

pub type DbResult<T> = Result<T, deadpool_postgres::PoolError>;

const MAX_CONNECTIONS: usize = 4;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

const SCHEMA: &str = include_str!("../schema.sql");

/// Prepares a connection pool. Connections open on first use and reopen after a restart.
pub fn connect(database_url: &str) -> DbResult<Pool> {
    let mut config: Config = database_url.parse()?;
    config.connect_timeout(CONNECT_TIMEOUT);
    Ok(Pool::builder(Manager::new(config, NoTls))
        .max_size(MAX_CONNECTIONS)
        .build()
        .expect("a pool without timeouts needs no runtime"))
}

pub async fn create_tables(db: &Pool) -> DbResult<()> {
    Ok(db.get().await?.batch_execute(SCHEMA).await?)
}

pub async fn load_bot_offset(db: &Pool) -> DbResult<i64> {
    let row = db
        .get()
        .await?
        .query_opt(
            "SELECT value FROM bot_state WHERE key = 'update_offset'",
            &[],
        )
        .await?;
    Ok(row.map_or(0, |row| row.get(0)))
}

pub async fn save_bot_offset(db: &Pool, offset: i64) -> DbResult<()> {
    db.get()
        .await?
        .execute(
            "INSERT INTO bot_state (key, value) VALUES ('update_offset', $1)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            &[&offset],
        )
        .await?;
    Ok(())
}

pub async fn register_subscriber(db: &Pool, chat_id: i64, now: i64) -> DbResult<SeriesStatus> {
    let client = db.get().await?;
    let changes = client
        .execute(
            "INSERT INTO subscribers (chat_id, next_send_at_ms)
             VALUES ($1, $2)
             ON CONFLICT (chat_id) DO UPDATE SET next_send_at_ms = excluded.next_send_at_ms
             WHERE subscribers.next_send_at_ms IS NULL AND subscribers.last_sent_day < $3",
            &[&chat_id, &now.saturating_add(DAY_MS), &LAST_DAY],
        )
        .await?;
    if changes > 0 {
        return Ok(SeriesStatus::Started);
    }

    let row = client
        .query_one(
            "SELECT last_sent_day FROM subscribers WHERE chat_id = $1",
            &[&chat_id],
        )
        .await?;
    if row.get::<_, i64>(0) == LAST_DAY {
        Ok(SeriesStatus::Completed)
    } else {
        Ok(SeriesStatus::Active)
    }
}

pub async fn stop_subscriber(db: &Pool, chat_id: i64) -> DbResult<()> {
    db.get()
        .await?
        .execute(
            "UPDATE subscribers SET next_send_at_ms = NULL WHERE chat_id = $1",
            &[&chat_id],
        )
        .await?;
    Ok(())
}

pub async fn mark_step_sent(db: &Pool, chat_id: i64, day: i64, now: i64) -> DbResult<()> {
    let next_send = (day != LAST_DAY).then(|| now.saturating_add(DAY_MS));
    db.get()
        .await?
        .execute(
            "UPDATE subscribers
             SET last_sent_day = $1, next_send_at_ms = $2
             WHERE chat_id = $3 AND next_send_at_ms IS NOT NULL AND last_sent_day = $4",
            &[&day, &next_send, &chat_id, &(day - 1)],
        )
        .await?;
    Ok(())
}

pub async fn get_due_warmup_messages(db: &Pool, now: i64) -> DbResult<Vec<DueWarmupMessage>> {
    let rows = db
        .get()
        .await?
        .query(
            "SELECT chat_id, last_sent_day
             FROM subscribers
             WHERE next_send_at_ms <= $1 AND last_sent_day < $2
             ORDER BY next_send_at_ms, chat_id",
            &[&now, &LAST_DAY],
        )
        .await?;
    Ok(rows
        .iter()
        .map(|row| {
            let sent = usize::try_from(row.get::<_, i64>(1)).expect("checked by the table");
            let step = &WARMUP_SCHEDULE[sent];
            DueWarmupMessage {
                chat_id: row.get(0),
                day: step.day,
                text: step.text,
            }
        })
        .collect())
}

/// Stores a question with its answer and keeps only the latest messages of the chat.
pub async fn append_exchange(
    db: &Pool,
    chat_id: i64,
    question: &str,
    answer: &str,
    now: i64,
) -> DbResult<()> {
    let mut conn = db.get().await?;
    let client = conn.transaction().await?;
    // Multiple answers can finish at once. Serialize only writers for the same
    // chat so a question and answer stay together and the limit is enforced.
    client
        .query_one("SELECT pg_advisory_xact_lock($1)", &[&chat_id])
        .await?;
    client
        .execute(
            "INSERT INTO chat_history (chat_id, role, content, created_at_ms)
             VALUES ($1, 'user', $2, $4), ($1, 'assistant', $3, $4)",
            &[&chat_id, &question, &answer, &now],
        )
        .await?;
    client
        .execute(
            "DELETE FROM chat_history
             WHERE chat_id = $1 AND id NOT IN (
               SELECT id FROM chat_history WHERE chat_id = $1 ORDER BY id DESC LIMIT $2
             )",
            &[&chat_id, &MAX_HISTORY_MESSAGES],
        )
        .await?;
    client.commit().await?;
    Ok(())
}

pub async fn get_chat_history(db: &Pool, chat_id: i64) -> DbResult<Vec<ChatTurn>> {
    let rows = db
        .get()
        .await?
        .query(
            "SELECT role, content FROM (
               SELECT id, role, content FROM chat_history
               WHERE chat_id = $1
               ORDER BY id DESC
               LIMIT $2
             ) latest ORDER BY id",
            &[&chat_id, &MAX_HISTORY_MESSAGES],
        )
        .await?;
    Ok(rows
        .iter()
        .map(|row| ChatTurn {
            role: row.get(0),
            content: row.get(1),
        })
        .collect())
}

pub async fn clear_chat_history(db: &Pool, chat_id: i64) -> DbResult<()> {
    db.get()
        .await?
        .execute("DELETE FROM chat_history WHERE chat_id = $1", &[&chat_id])
        .await?;
    Ok(())
}

/// Finds the catalog documents that share the most words with the question.
pub async fn query_catalog_snippets(db: &Pool, query: &str, limit: usize) -> DbResult<Vec<String>> {
    let terms = extract_query_terms(query);
    if terms.is_empty() {
        return Ok(Vec::new());
    }
    let limit = i64::try_from(limit).unwrap_or(i64::MAX);
    // Rank in PostgreSQL so only the relevant excerpts cross the connection.
    // strpos treats user-supplied terms literally and retains the old scoring.
    let rows = db
        .get()
        .await?
        .query(
            "SELECT title, url, text FROM search_documents
             CROSS JOIN LATERAL (
                 SELECT sum(3 * (strpos(title_blob, term) > 0)::int
                              + (strpos(search_blob, term) > 0)::int) AS score
                 FROM unnest($1::text[]) AS terms(term)
             ) AS scores
             WHERE score > 0
             ORDER BY score DESC, doc_id
             LIMIT $2",
            &[&terms, &limit],
        )
        .await?;

    Ok(rows
        .iter()
        .map(|row| {
            let title: &str = row.get(0);
            let url: &str = row.get(1);
            let text: &str = row.get(2);
            let compact = text.split_whitespace().collect::<Vec<_>>().join(" ");
            let excerpt = truncate_chars(&compact, CATALOG_EXCERPT_CHARS);
            format!("- {title} ({url}): {excerpt}")
        })
        .collect())
}
