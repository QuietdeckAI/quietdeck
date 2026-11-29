-- The person's Work answers waiting to be typed into a busy session as theirs (Fleetlayer's say types only into an
-- idle session with an empty input line). Retried until it's idle; after 30 minutes the deck sends it as its own
-- message instead and tells the Work document's writer.
CREATE TABLE pending_says (
    id INTEGER PRIMARY KEY,
    to_session TEXT NOT NULL,
    person TEXT NOT NULL,
    line TEXT NOT NULL,
    note_said TEXT NOT NULL,
    note_fallback TEXT NOT NULL,
    writer TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    error TEXT
);
