//! Approve All on a report: what it sweeps up, and which documents History keeps (sc-11232).

use quietdeck_types::document::DocumentKind;
use quietdeck_types::report::ReportSet;

use super::tests::{approve_report_now, doc_of, me};
use super::{inbox, snapshots_between};
use crate::state::AppState;
use quietdeck_types::action::SessionRef;

#[tokio::test]
async fn approve_all_never_sweeps_up_a_session_close() {
    let state = AppState::for_tests().await;
    let open = quietdeck_types::card::CardState::Open;
    let archive: quietdeck_types::card::CardInput = serde_json::from_value(serde_json::json!({
        "account": "personal", "thread_key": "t1", "subject": "s", "summary": "x", "section": "actions",
        "reason": "r", "actions": [{"type": "archive", "account": "personal", "thread_id": "t1"}]}))
    .unwrap();
    let close: quietdeck_types::card::CardInput = serde_json::from_value(serde_json::json!({
        "account": "sessions", "thread_key": "t2", "subject": "s", "summary": "x", "section": "actions",
        "reason": "r", "actions": [{"type": "session", "op": "close", "to": {"node": "mac", "tab": "security"}}]}))
    .unwrap();
    let mail = crate::store::cards::add(&state.db, &me(), &archive, open, None).await.unwrap().card;
    let close = crate::store::cards::add(&state.db, &me(), &close, open, None).await.unwrap().card;
    let md = format!(
        "1. **Receipt:** archive it.\n   <Default cards=\"c_{}\">Archive</Default>\n\
         2. **security:** close it?\n   <Default cards=\"c_{}\">Close the session</Default>\n",
        mail.id, close.id
    );
    let r = super::set(
        &state,
        &me(),
        &inbox(&state.db).await.unwrap(),
        ReportSet { markdown: md, base: None, new: true, change: None, allow_shrink: false },
    )
    .await
    .unwrap();
    let a = approve_report_now(&state, &r).await;
    assert_eq!(a.cards, vec![mail.id]);
    assert_eq!(a.skipped.iter().map(|s| s.card_id).collect::<Vec<_>>(), vec![close.id]);
}

#[tokio::test]
async fn history_keeps_every_inbox_kind_document_and_never_work() {
    let state = AppState::for_tests().await;
    let open = quietdeck_types::card::CardState::Open;
    let mut snapshots = 0;
    for (kind, thread, tab, kept) in
        [(DocumentKind::Inbox, "t1", "mail", true), (DocumentKind::Work, "t2", "work", false)]
    {
        let writer = SessionRef { node: "n1".into(), tab: tab.into(), session_id: None };
        let input: quietdeck_types::card::CardInput = serde_json::from_value(serde_json::json!({
            "account": "personal", "thread_key": thread, "subject": "s", "summary": "x", "section": "actions",
            "reason": "r", "actions": [{"type": "archive", "account": "personal", "thread_id": thread}]}))
        .unwrap();
        let card = crate::store::cards::add(&state.db, &me(), &input, open, None).await.unwrap().card;
        let doc = doc_of(&state, &format!("Doc {thread}"), kind, ("n1", tab)).await;
        let md = format!("1. **Receipt:** archive it.\n   <Default cards=\"c_{}\">Archive</Default>\n", card.id);
        let set = ReportSet { markdown: md, base: None, new: false, change: None, allow_shrink: false };
        let r = super::set(&state, &writer, &doc, set).await.unwrap();
        assert_eq!(approve_report_now(&state, &r).await.cards, vec![card.id], "{kind:?}");
        snapshots += usize::from(kept);
        let kept_now = snapshots_between(&state.db, 0, i64::MAX).await.unwrap().len();
        assert_eq!(kept_now, snapshots, "a second Inbox-kind document is kept for History, a Work one isn't");
    }
}
