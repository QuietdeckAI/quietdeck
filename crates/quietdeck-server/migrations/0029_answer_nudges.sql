-- When the agent was told that his messages wait for it, after delivering them failed (it was offline, or Fleetlayer
-- refused): the deck retries that once a minute until it gets through, so a message never waits unnoticed.
ALTER TABLE report_answers ADD COLUMN nudged_at INTEGER;
