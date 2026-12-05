-- The tasks on the person's own board that must not be forgotten (sc-9098): overdue, due soon or bills, as the runner
-- last listed them (each list replaces the last). `missing_since` is when the check first found one absent from Work,
-- cleared once it's there; `told_at` when the overseer was last told about it. `due_listed_at` on the overseer watch
-- is when the last list came, so a runner that stopped listing shows apart from an overseer that stopped listening.
CREATE TABLE due_tasks (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    deadline TEXT,
    labels TEXT NOT NULL,
    node TEXT NOT NULL,
    missing_since INTEGER,
    told_at INTEGER
);
ALTER TABLE overseer_watch ADD COLUMN due_listed_at INTEGER;
