-- Push notifications on the phone app (sc-9545): the phone registers with a push relay (Fleetlayer's fleetlayer-push,
-- which holds the Apple and Google keys) and gives the deck the relay's address, its handle there, and an age
-- post-quantum recipient (age1pq1…) whose identity never leaves the phone. Pings are sealed to it, so the relay, Apple
-- and Google see only that something arrived. One row per signed-in phone, gone with its sign-in.
CREATE TABLE phone_push (
    token_hash TEXT PRIMARY KEY REFERENCES auth_sessions(token_hash) ON DELETE CASCADE,
    relay TEXT NOT NULL,
    handle TEXT NOT NULL,
    recipient TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
