-- The Status board: each agent's own row (`quietdeck status`), every change to it, and what the deck's check-ins need
-- (a session's last real work, and its last check-in).
CREATE TABLE board_rows (
    node TEXT NOT NULL,
    session_id TEXT NOT NULL,
    title TEXT,
    progress INTEGER,
    ongoing INTEGER NOT NULL DEFAULT 0,
    story TEXT,
    story_url TEXT,
    pr TEXT,
    pr_url TEXT,
    updated_at INTEGER NOT NULL,
    -- When it reached 100%: it stays on the board for two hours after.
    done_at INTEGER,
    PRIMARY KEY (node, session_id)
);

CREATE TABLE board_history (
    id INTEGER PRIMARY KEY,
    node TEXT NOT NULL,
    session_id TEXT NOT NULL,
    title TEXT,
    progress INTEGER,
    ongoing INTEGER NOT NULL DEFAULT 0,
    story TEXT,
    pr TEXT,
    -- self: the agent on its own; checkin: answering a check-in; same: confirmed unchanged; clear: removed.
    source TEXT NOT NULL,
    at INTEGER NOT NULL
);
CREATE INDEX board_history_session ON board_history (node, session_id, at);

CREATE TABLE board_watch (
    node TEXT NOT NULL,
    session_id TEXT NOT NULL,
    last_work_at INTEGER,
    checkin_at INTEGER,
    PRIMARY KEY (node, session_id)
);
