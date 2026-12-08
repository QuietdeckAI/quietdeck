-- The deck no longer types the person's Work answers into sessions (sc-11232: questions go through Fleetlayer), so
-- the queue of answers waiting to be typed in goes. report_answers.ask and .retyped_at stay, unused and nullable.
DROP TABLE IF EXISTS pending_says;
