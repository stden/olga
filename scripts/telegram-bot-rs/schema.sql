CREATE TABLE IF NOT EXISTS subscribers (
  chat_id BIGINT PRIMARY KEY,
  last_sent_day BIGINT NOT NULL DEFAULT 0 CHECK (last_sent_day BETWEEN 0 AND 7),
  next_send_at_ms BIGINT
);
CREATE INDEX IF NOT EXISTS idx_subscribers_next ON subscribers (next_send_at_ms);
CREATE TABLE IF NOT EXISTS chat_history (
  id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  chat_id BIGINT NOT NULL,
  role TEXT NOT NULL CHECK (role IN ('user', 'assistant')),
  content TEXT NOT NULL,
  created_at_ms BIGINT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_chat_history_chat_id ON chat_history (chat_id, id);
CREATE TABLE IF NOT EXISTS bot_state (
  key TEXT PRIMARY KEY,
  value BIGINT NOT NULL
);
