-- Made-up mail to try the Inbox with (sc-11177): the empty Inbox's "Try it with sample mail" loads sample cards and
-- a sample report. Approving a sample finishes it without handing it to anyone; "Clear samples", or the first real
-- Inbox report, deletes them all.
ALTER TABLE cards ADD COLUMN sample INTEGER NOT NULL DEFAULT 0;
ALTER TABLE reports ADD COLUMN sample INTEGER NOT NULL DEFAULT 0;
