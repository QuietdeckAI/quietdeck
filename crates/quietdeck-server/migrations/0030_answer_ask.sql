-- The question about a session that an answer was to (its text, options and session, as JSON), so a failed answer can
-- be typed in again after the writer has taken the question off the page.
ALTER TABLE report_answers ADD COLUMN ask TEXT;
