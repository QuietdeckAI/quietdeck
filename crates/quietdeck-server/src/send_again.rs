//! Send again (sc-11156): a message of his on a report that hasn't reached its agent yet. The deck tries again every
//! minute (`reports::nudge_waiting_answers`); this tries at once, when he presses Send again under the message. Like
//! the minute's try, it tells the agent to run `quietdeck report answers`, which marks the message as reached.

use axum::Json;
use axum::extract::{Path, State};
use quietdeck_types::node::Delivered;
use quietdeck_types::relay::{DeliveryError, DeliveryKind};

use crate::auth::Owner;
use crate::db::now_ms;
use crate::error::{AppError, AppResult};
use crate::openapi::Id;
use crate::state::AppState;

/// `POST /report/answers/{id}/send-again`.
pub async fn report_answer_send_again(
    State(state): State<AppState>,
    _owner: Owner,
    Path(Id { id }): Path<Id>,
) -> AppResult<Json<Delivered>> {
    Ok(Json(send_again(&state, id).await?))
}

/// Tells the agent behind answer `id` that it's waiting, now; marks it told, so the minute's retry leaves it alone.
pub async fn send_again(state: &AppState, id: i64) -> AppResult<Delivered> {
    let row: Option<(Option<i64>, String, String, String, i64)> = sqlx::query_as(
        "SELECT a.picked_up_at, a.kind, r.posted_node, r.posted_tab, r.document_id \
         FROM report_answers a JOIN reports r ON r.id = a.report_id WHERE a.id = ?",
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?;
    let Some((picked_up_at, kind, node, tab, doc)) = row else {
        return Err(AppError::NotFound("no such message".into()));
    };
    if kind == "reply" {
        return Err(AppError::BadRequest("that's the agent's own reply".into()));
    }
    if picked_up_at.is_some() {
        return Err(AppError::Conflict(format!("{tab} already has it.")));
    }
    let slug = crate::documents::get(&state.db, doc).await.map(|d| d.slug).unwrap_or_default();
    let flag = if slug.is_empty() || slug == "inbox" { String::new() } else { format!(" --doc {slug}") };
    let text = format!(
        "From the deck: a message from him on the {slug} report hasn't reached you yet, and he asked to send it again. \
         Run `quietdeck report answers{flag}` to read it and act on it."
    );
    let to = format!("{tab}@{node}");
    let delivered =
        crate::relay::send(&state.db, &state.hub, &to, DeliveryKind::Deck, text).await.map_err(|e| match e {
            DeliveryError::SessionOffline { .. } | DeliveryError::NodeOffline { .. } => {
                AppError::Offline(format!("{tab} isn't running, so it didn't get that."))
            }
            DeliveryError::SessionNotFound { .. } => AppError::NotFound(e.to_string()),
            DeliveryError::Ambiguous { .. } => AppError::BadRequest(e.to_string()),
            DeliveryError::Failed { .. } => AppError::Unavailable(e.to_string()),
        })?;
    sqlx::query("UPDATE report_answers SET nudged_at = ? WHERE id = ?")
        .bind(now_ms())
        .bind(id)
        .execute(&state.db)
        .await?;
    Ok(delivered)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use quietdeck_types::action::SessionRef;
    use quietdeck_types::directory::SessionInfo;
    use quietdeck_types::node::{DeckFrame, DeckRequest, Reply};
    use quietdeck_types::report::ReportSet;

    use super::*;

    /// One message of his on the Inbox, written by `triage@agents`, that hasn't reached it.
    async fn waiting(state: &AppState, picked_up_at: Option<i64>) -> i64 {
        let triage = SessionRef { node: "agents".into(), tab: "triage".into(), session_id: None };
        let set = ReportSet { markdown: "# Inbox".into(), base: None, new: true, change: None };
        let inbox = crate::reports::inbox(&state.db).await.unwrap();
        let r = crate::reports::set(state, &triage, &inbox, set).await.unwrap();
        let (id,): (i64,) = sqlx::query_as(
            "INSERT INTO report_answers (report_id, report_version, control, kind, about, value, answered_at, \
             picked_up_at) VALUES (?, 1, 'x', 'change', 'x', 'Do it', ?, ?) RETURNING id",
        )
        .bind(r.id)
        .bind(now_ms())
        .bind(picked_up_at)
        .fetch_one(&state.db)
        .await
        .unwrap();
        id
    }

    #[tokio::test]
    async fn send_again_tells_the_agent_at_once_and_the_minutes_retry_leaves_it() {
        let state = AppState::for_tests().await;
        let id = waiting(&state, None).await;
        let session: SessionInfo = serde_json::from_value(serde_json::json!({
            "session_id": "s1", "agent": "claude", "tab": "triage", "address": "w1:p1", "status": "idle",
            "status_changed_at": jiff::Timestamp::now(), "running": true}))
        .unwrap();
        crate::store::sessions::upsert(&state.db, &state.config, "agents", &session).await.unwrap();
        let mut reg = state.hub.register("agents").await;

        let sent = tokio::spawn({
            let state = state.clone();
            async move { send_again(&state, id).await }
        });
        let frame = tokio::time::timeout(Duration::from_secs(5), reg.rx.recv()).await.expect("the agent is told");
        let Some(DeckFrame::Request { id: req, request: DeckRequest::Deliver { delivery } }) = frame else {
            panic!("expected a delivery, got {frame:?}")
        };
        assert_eq!(delivery.target.tab, "triage");
        assert!(delivery.body.contains("Run `quietdeck report answers` to read it"), "{}", delivery.body);
        reg.resolve(req, Reply::ok(&Delivered::Socket)).await;
        sent.await.unwrap().unwrap();

        let (nudged,): (Option<i64>,) = sqlx::query_as("SELECT nudged_at FROM report_answers WHERE id = ?")
            .bind(id)
            .fetch_one(&state.db)
            .await
            .unwrap();
        assert!(nudged.is_some(), "told, so the minute's retry doesn't tell it again");
    }

    #[tokio::test]
    async fn send_again_says_why_when_it_cant() {
        let state = AppState::for_tests().await;
        let id = waiting(&state, None).await;
        // No such session here: nothing is marked, so the minute's retry keeps trying.
        assert!(send_again(&state, id).await.is_err());
        let (nudged,): (Option<i64>,) = sqlx::query_as("SELECT nudged_at FROM report_answers WHERE id = ?")
            .bind(id)
            .fetch_one(&state.db)
            .await
            .unwrap();
        assert!(nudged.is_none());

        let reached = waiting(&state, Some(now_ms())).await;
        let err = send_again(&state, reached).await.unwrap_err().to_string();
        assert_eq!(err, "triage already has it.");
        assert!(matches!(send_again(&state, 999).await, Err(AppError::NotFound(_))));
    }
}
