-- A waiting answer is tried again no sooner than next_at (a minute apart, one try per session at a time), so the
-- deck's retries never use up Fleetlayer's per-session limit on acts (10 a minute). told_writer: the writer has heard
-- that the session's input line has text in it, which waiting alone won't fix.
ALTER TABLE pending_says ADD COLUMN next_at INTEGER NOT NULL DEFAULT 0;
ALTER TABLE pending_says ADD COLUMN told_writer INTEGER NOT NULL DEFAULT 0;
-- When an answer whose typed delivery failed was typed in again (`POST /report/answers/retype`): once only.
ALTER TABLE report_answers ADD COLUMN retyped_at INTEGER;
