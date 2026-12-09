//! His answers and the agent's replies as the deck keeps them, and where each of his stands until the agent has it.

use quietdeck_types::report::{AnswerDelivery, AnswerKind, ReportAnswer};

use super::nudge::NUDGE_WITHIN_MS;
use crate::db::{now_ms, ts};

#[derive(sqlx::FromRow)]
pub(super) struct AnswerRow {
    id: i64,
    report_version: i64,
    control: String,
    kind: String,
    about: String,
    value: String,
    answered_at: i64,
    picked_up_at: Option<i64>,
    nudged_at: Option<i64>,
    cards: Option<String>,
}

impl From<AnswerRow> for ReportAnswer {
    fn from(r: AnswerRow) -> ReportAnswer {
        let kind = match r.kind.as_str() {
            KIND_CHANGE => AnswerKind::Change,
            KIND_REPLY => AnswerKind::Reply,
            _ => AnswerKind::Choice,
        };
        ReportAnswer {
            id: r.id,
            report_version: r.report_version,
            control: r.control,
            kind,
            about: r.about,
            value: r.value,
            answered_at: ts(r.answered_at),
            picked_up: r.picked_up_at.is_some(),
            cards: r.cards,
            delivery: delivery(kind, r.picked_up_at, r.nudged_at, r.answered_at, now_ms()),
        }
    }
}

/// Where a message of his stands at `now` (sc-11569). The minute's retry (`nudge_waiting_answers`) stops once the
/// agent has been told it's waiting, and a day after he wrote it; until the agent runs `quietdeck report answers` the
/// line under the message says which.
fn delivery(
    kind: AnswerKind,
    picked_up_at: Option<i64>,
    nudged_at: Option<i64>,
    answered_at: i64,
    now: i64,
) -> Option<AnswerDelivery> {
    if kind == AnswerKind::Reply || picked_up_at.is_some() {
        None
    } else if nudged_at.is_some() {
        Some(AnswerDelivery::Told)
    } else if answered_at <= now - NUDGE_WITHIN_MS {
        Some(AnswerDelivery::GaveUp)
    } else {
        Some(AnswerDelivery::Retrying)
    }
}

const KIND_CHANGE: &str = "change";
pub(super) const KIND_CHOICE: &str = "choice";
pub(super) const KIND_REPLY: &str = "reply";

pub(super) fn kind_str(k: AnswerKind) -> &'static str {
    match k {
        AnswerKind::Change => KIND_CHANGE,
        AnswerKind::Choice => KIND_CHOICE,
        AnswerKind::Reply => KIND_REPLY,
    }
}

#[cfg(test)]
mod tests {
    use quietdeck_types::action::SessionRef;
    use quietdeck_types::report::ReportSet;

    use super::*;
    use crate::state::AppState;

    const NOW: i64 = 1_800_000_000_000;
    const HOUR: i64 = 3_600_000;

    #[test]
    fn each_state_says_where_his_message_stands() {
        let change = AnswerKind::Change;
        // Written a minute ago, not reached yet: the minute's retry is on it.
        assert_eq!(delivery(change, None, None, NOW - 60_000, NOW), Some(AnswerDelivery::Retrying));
        assert_eq!(delivery(change, None, None, NOW - 23 * HOUR, NOW), Some(AnswerDelivery::Retrying));
        // The agent was told it's waiting, and hasn't taken it.
        assert_eq!(delivery(change, None, Some(NOW - HOUR), NOW - 2 * HOUR, NOW), Some(AnswerDelivery::Told));
        assert_eq!(delivery(change, None, Some(NOW - 30 * HOUR), NOW - 30 * HOUR, NOW), Some(AnswerDelivery::Told));
        // A day of tries, none reached it: the deck stopped.
        assert_eq!(delivery(change, None, None, NOW - 24 * HOUR, NOW), Some(AnswerDelivery::GaveUp));
        assert_eq!(delivery(AnswerKind::Choice, None, None, NOW - 48 * HOUR, NOW), Some(AnswerDelivery::GaveUp));
        // The agent has it, told or not, early or late; and its own replies have no line.
        assert_eq!(delivery(change, Some(NOW), None, NOW - 60_000, NOW), None);
        assert_eq!(delivery(change, Some(NOW), Some(NOW - HOUR), NOW - 48 * HOUR, NOW), None);
        assert_eq!(delivery(AnswerKind::Reply, None, None, NOW - 48 * HOUR, NOW), None);
    }

    #[tokio::test]
    async fn the_inbox_carries_each_messages_state_and_only_while_its_waiting() {
        let state = AppState::for_tests().await;
        let triage = SessionRef { node: "agents".into(), tab: "triage".into(), session_id: None };
        let inbox = crate::reports::inbox(&state.db).await.unwrap();
        let set = ReportSet { markdown: "# Inbox".into(), new: true, ..Default::default() };
        let r = crate::reports::set(&state, &triage, &inbox, set).await.unwrap();
        let now = now_ms();
        let rows: [(&str, i64, Option<i64>, Option<i64>); 5] = [
            ("change", now - 60_000, None, None),
            ("change", now - 2 * HOUR, None, Some(now - HOUR)),
            ("change", now - 25 * HOUR, None, None),
            ("change", now - 2 * HOUR, Some(now - HOUR), Some(now - HOUR)),
            ("reply", now - 25 * HOUR, None, None),
        ];
        for (kind, answered, picked_up, nudged) in rows {
            sqlx::query(
                "INSERT INTO report_answers (report_id, report_version, control, kind, about, value, answered_at, \
                 picked_up_at, nudged_at) VALUES (?, 1, 'x', ?, 'x', 'Do it', ?, ?, ?)",
            )
            .bind(r.id)
            .bind(kind)
            .bind(answered)
            .bind(picked_up)
            .bind(nudged)
            .execute(&state.db)
            .await
            .unwrap();
        }
        let report = crate::reports::current(&state.db, inbox.id).await.unwrap().unwrap();
        let states: Vec<_> = report.answers.iter().map(|a| a.delivery).collect();
        assert_eq!(
            states,
            vec![Some(AnswerDelivery::Retrying), Some(AnswerDelivery::Told), Some(AnswerDelivery::GaveUp), None, None]
        );
        let json = serde_json::to_value(&report.answers[3]).unwrap();
        assert!(json.get("delivery").is_none(), "absent once the agent has it, so older clients see nothing new");
        assert_eq!(serde_json::to_value(&report.answers[2]).unwrap()["delivery"], "gave_up");
    }
}
