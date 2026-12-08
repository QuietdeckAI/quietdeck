-- Every version of each report's text, written with the edit that made it, so a version an edit broke can be read
-- back (`quietdeck report show --version N`, sc-11082: Work v1564 lost about 190 of its 210 lines to a broken edit
-- script on 8 Dec 2026, and the deck kept only the live text). Each write prunes: an open report keeps every version
-- from the last 48 hours and at least its last 200; a closed report's versions go after 48 hours.
CREATE TABLE report_versions (
    id INTEGER PRIMARY KEY,
    report_id INTEGER NOT NULL REFERENCES reports (id),
    version INTEGER NOT NULL,
    markdown TEXT NOT NULL,
    at INTEGER NOT NULL
);
CREATE UNIQUE INDEX report_versions_version ON report_versions (report_id, version);
CREATE INDEX report_versions_at ON report_versions (at);
