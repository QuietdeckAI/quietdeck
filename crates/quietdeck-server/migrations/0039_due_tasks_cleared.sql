-- When an entry that named the task's story cleared itself (sc-11802): the story reached Done or its PR merged, so the
-- due check leaves it alone for a day while the runner's list catches up, instead of telling the overseer it's "due
-- soon and not on Work" right after the overseer took it off.
ALTER TABLE due_tasks ADD COLUMN cleared_at INTEGER;
