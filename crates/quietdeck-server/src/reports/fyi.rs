//! Clearing a Work document's FYI list, and telling its writer so.

use axum::Json;
use axum::extract::{Query, State};
use quietdeck_types::api::Changed;
use quietdeck_types::document::{Document, DocumentKind};
use quietdeck_types::relay::DeliveryKind;
use quietdeck_types::report::Report;

use super::{current, keep_version, open_row, track_items};
use crate::api::DocQuery;
use crate::auth::Owner;
use crate::db::now_ms;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// `POST /report/fyi/clear`.
pub async fn report_fyi_clear(
    State(state): State<AppState>,
    _owner: Owner,
    Query(q): Query<DocQuery>,
) -> AppResult<Json<Option<Report>>> {
    let doc = crate::documents::resolve(&state.db, q.doc.as_deref(), None).await?;
    Ok(Json(fyi_clear(&state, &doc).await?))
}

/// A Work document's "Archive all" on its FYI part (and Approve All there): the FYI items go, as a new version, and
/// the document's writer is told. Answers nothing when there was nothing to clear.
pub async fn fyi_clear(state: &AppState, doc: &Document) -> AppResult<Option<Report>> {
    if doc.kind != DocumentKind::Work {
        return Err(AppError::BadRequest(format!("the {} document has no FYI part to clear", doc.name)));
    }
    let Some(r) = open_row(&state.db, doc.id).await? else { return Ok(None) };
    let Some(cleared) = quietdeck_types::report::fyi_cleared(&r.markdown) else { return Ok(None) };
    let now = now_ms();
    let mut tx = crate::db::write_tx(&state.db).await?;
    let done = sqlx::query(
        "UPDATE reports SET markdown = ?, version = version + 1, updated_at = ? WHERE id = ? AND version = ?",
    )
    .bind(&cleared)
    .bind(now)
    .bind(r.id)
    .bind(r.version)
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::Conflict("the document changed: read it again, then clear".into()));
    }
    sqlx::query("INSERT INTO report_changes (report_id, version, summary, cards, at) VALUES (?, ?, ?, '[]', ?)")
        .bind(r.id)
        .bind(r.version + 1)
        .bind("Cleared the FYI list")
        .bind(now)
        .execute(&mut *tx)
        .await?;
    track_items(&mut tx, doc.id, &cleared, now).await?;
    keep_version(&mut tx, r.id, r.version + 1, &cleared, now).await?;
    tx.commit().await?;
    state.changed(Changed::Cards);
    tell_writer(state, doc, r.version + 1);
    current(&state.db, doc.id).await
}

/// The writer hears that its FYI list was cleared, as a message from the deck, without the clear waiting for it. A
/// writer that only saw it on its next `report show` kept appending to a section that was gone, then put back what
/// the person had archived (7 Dec 2026: 29 items, 9 versions later).
fn tell_writer(state: &AppState, doc: &Document, version: i64) {
    let (Some(node), Some(tab)) = (&doc.writer_node, &doc.writer_tab) else { return };
    let to = format!("{tab}@{node}");
    let text = format!(
        "From the deck: he cleared {}'s FYI list (v{version}). It's empty now: read the document again before you \
         edit it, add only new items, and don't put back what was there.",
        doc.name
    );
    let state = state.clone();
    tokio::spawn(async move {
        if let Err(e) = crate::relay::send(&state.db, &state.hub, &to, DeliveryKind::Deck, text).await {
            tracing::warn!(%to, error = %e, "telling the writer its FYI list was cleared");
        }
    });
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use quietdeck_types::action::SessionRef;
    use quietdeck_types::directory::SessionInfo;
    use quietdeck_types::document::DocumentAdd;
    use quietdeck_types::node::{DeckFrame, DeckRequest, Delivered, Reply};
    use quietdeck_types::report::ReportSet;

    use super::*;

    #[tokio::test]
    async fn clearing_fyi_tells_the_documents_writer_once_and_only_when_something_went() {
        let state = AppState::for_tests().await;
        let overseer = SessionRef { node: "agents".into(), tab: "overseer".into(), session_id: None };
        let add: DocumentAdd = serde_json::from_value(serde_json::json!({
            "slug": "work", "name": "Work", "tab": "Work", "kind": "work",
            "writer_node": "agents", "writer_tab": "overseer"}))
        .unwrap();
        let work = crate::documents::add(&state, add).await.unwrap();
        let session: SessionInfo = serde_json::from_value(serde_json::json!({
            "session_id": "s1", "agent": "claude", "tab": "overseer", "address": "w1:p1", "status": "idle",
            "status_changed_at": jiff::Timestamp::now(), "running": true}))
        .unwrap();
        crate::store::sessions::upsert(&state.db, &state.config, "agents", &session).await.unwrap();
        let mut reg = state.hub.register("agents").await;
        let md = "# Needs you\n\n1. **ci:** look?\n\n## FYI\n\n- `ci` finished: green.\n- `docs` shipped.\n";
        let set = ReportSet { markdown: md.into(), base: None, new: false, change: None, allow_shrink: false };
        let before = super::super::set(&state, &overseer, &work, set).await.unwrap();

        let after = fyi_clear(&state, &work).await.unwrap().unwrap();
        assert_eq!(after.version, before.version + 1);
        let frame = tokio::time::timeout(Duration::from_secs(5), reg.rx.recv()).await.expect("the writer is told");
        let Some(DeckFrame::Request { id, request: DeckRequest::Deliver { delivery } }) = frame else {
            panic!("expected a delivery, got {frame:?}")
        };
        assert_eq!(delivery.target.tab, "overseer");
        assert_eq!(delivery.kind, DeliveryKind::Deck);
        let said = format!("he cleared Work's FYI list (v{}). It's empty now", after.version);
        assert!(delivery.body.contains(&said), "{}", delivery.body);
        reg.resolve(id, Reply::ok(&Delivered::Socket)).await;

        // Nothing left to clear: no new version, and nothing said.
        assert!(fyi_clear(&state, &work).await.unwrap().is_none());
        assert!(reg.rx.try_recv().is_err(), "an empty FYI list is no news");
    }
}
