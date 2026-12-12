-- When the status board first saw each session, so a new one has a window to start before its first check-in
-- (12 Dec 2026: brand-new Codex sessions got "you have no row yet" as their first message). Rows from before have
-- none and count as long seen.
ALTER TABLE board_watch ADD COLUMN first_seen_at INTEGER;
