-- The answer a waiting retype is for: if it's never typed in, the answer may be retyped again (its retyped_at clears).
ALTER TABLE pending_says ADD COLUMN answer_id INTEGER;
-- Answers retyped before this column existed weren't typed in (Fleetlayer misread Claude Code's suggested prompt as
-- typing, 29 Nov 2026): they may be retyped again.
UPDATE report_answers SET retyped_at = NULL WHERE retyped_at IS NOT NULL;
