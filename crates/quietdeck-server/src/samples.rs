//! Sample mail (sc-11177): made-up cards and an Inbox report naming them, so a newcomer can try the Inbox and approve
//! something before Gmail and an agent are set up. Only the empty Inbox loads them, never over a real report.
//!
//! - Samples are marked in the database (`cards.sample`, `reports.sample`). Approving one finishes it at once as done,
//!   with its actions stopped and "Sample: nothing was sent.", and hands it to no agent or runner ([`finish`]).
//! - "Clear samples" deletes them, from History too ([`clear`]), and so does the first real Inbox report
//!   ([`make_way`]).

use axum::Json;
use axum::extract::State;
use quietdeck_types::SessionRef;
use quietdeck_types::api::Changed;
use quietdeck_types::card::{CardInput, CardState};
use quietdeck_types::document::{Document, INBOX_ID};
use quietdeck_types::report::Report;
use serde_json::json;

use crate::auth::Owner;
use crate::db::{Db, now_ms};
use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// What a change, comment, chat message or adjustment on a sample is answered with: no agent would get it.
pub const NO_CHANGES: &str = "Samples don't take changes.";

/// The result line a sample card finishes with.
pub const NOTHING_SENT: &str = "Sample: nothing was sent.";

/// The account samples are on: one no deck.yaml names, so no "View email" link opens a mailbox.
const ACCOUNT: &str = "sample";

/// Who the samples are from, as History shows them.
fn poster() -> SessionRef {
    SessionRef { node: "deck".into(), tab: "samples".into(), session_id: None }
}

/// The three made-up emails: a meeting reply to send, a receipt to file, a newsletter to archive.
fn cards() -> Vec<CardInput> {
    let card = |thread: &str, name: &str, address: &str, subject: &str, summary: &str, section: &str, actions| {
        serde_json::from_value::<CardInput>(json!({
            "account": ACCOUNT, "thread_key": thread, "to": "you@example.com",
            "sender": {"name": name, "address": address}, "sender_auth": {"dmarc_pass": true, "dkim_pass": true},
            "subject": subject, "summary": summary, "section": section, "reason": "A sample.", "actions": actions,
        }))
        .expect("a sample card")
    };
    let archive = |thread: &str| json!({"type": "archive", "account": ACCOUNT, "thread_id": thread});
    let mut lunch = card(
        "sample-lunch",
        "Priya Shah",
        "priya@example.org",
        "Lunch on Friday?",
        "Priya asks whether Friday lunch works",
        "actions",
        json!([{"type": "reply", "account": ACCOUNT, "thread_id": "sample-lunch", "reply_to_message_id": "sample-1",
                "from": "you@example.com", "to": ["priya@example.org"], "subject": "Re: Lunch on Friday?",
                "body": "Friday at 12:30 works for me. See you there."}]),
    );
    lunch.excerpt = Some("Are you free for lunch on Friday? 12:30 at the place by the river?".into());
    let mut receipt = card(
        "sample-receipt",
        "Northwind Hosting",
        "billing@northwind.example.com",
        "Your receipt for December",
        "Receipt, paid by card",
        "actions",
        json!([{"type": "label", "account": ACCOUNT, "thread_id": "sample-receipt", "add": ["Receipts"]},
               archive("sample-receipt")]),
    );
    receipt.facts = vec![quietdeck_types::card::Fact { label: "Amount".into(), value: "$12.00".into() }];
    let news = card(
        "sample-news",
        "Field Notes",
        "news@fieldnotes.example.com",
        "Field Notes, issue 41",
        "Newsletter",
        "archive_list",
        json!([archive("sample-news")]),
    );
    vec![lunch, receipt, news]
}

/// The report naming the cards, in the order [`cards`] gives them.
fn markdown(ids: &[i64]) -> String {
    format!(
        "These are samples: made-up mail to try the Inbox with. Approving them sends nothing.\n\n\
         # Needs you\n\n\
         1. **Priya asks whether lunch on Friday works.** She suggests 12:30.\n   \
         <Default cards=\"c_{}\">Reply that Friday at 12:30 works</Default>\n\
         2. **A $12.00 receipt from Northwind Hosting,** paid by card.\n   \
         <Default cards=\"c_{}\">Label it Receipts and archive</Default>\n\n\
         ---\n\n\
         # Archive\n\n\
         ## Newsletters\n\n\
         - Field Notes, issue 41\n\n\
         <Default id=\"archive-all\" cards=\"c_{}\">Archive all</Default>\n",
        ids[0], ids[1], ids[2]
    )
}

/// `POST /inbox/samples`: load the samples into the empty Inbox. Refused once the Inbox has had a real report; loading
/// again while they're there answers with the same report.
pub async fn load(state: &AppState) -> AppResult<Report> {
    if !crate::reports::enabled(&state.db).await? {
        return Err(AppError::Conflict(crate::reports::OFF.into()));
    }
    let real: Option<(i64,)> = sqlx::query_as("SELECT id FROM reports WHERE document_id = ? AND sample = 0 LIMIT 1")
        .bind(INBOX_ID)
        .fetch_optional(&state.db)
        .await?;
    if real.is_some() {
        return Err(AppError::Conflict("the Inbox has a report already: samples go only into an empty Inbox".into()));
    }
    if let Some(r) = crate::reports::current(&state.db, INBOX_ID).await? {
        return Ok(r);
    }
    // A minute old, so Approve All's settle window (a card that just changed waits) never holds them back.
    let at = now_ms() - 60_000;
    let mut ids = Vec::new();
    for input in cards() {
        let id = crate::store::cards::add(&state.db, &poster(), &input, CardState::Open, None).await?.card.id;
        sqlx::query("UPDATE cards SET sample = 1, prepared_at = ?, updated_at = ? WHERE id = ?")
            .bind(at)
            .bind(at)
            .bind(id)
            .execute(&state.db)
            .await?;
        ids.push(id);
    }
    let me = poster();
    sqlx::query(
        "INSERT INTO reports (markdown, posted_node, posted_tab, created_at, updated_at, document_id, sample) \
         VALUES (?, ?, ?, ?, ?, ?, 1)",
    )
    .bind(markdown(&ids))
    .bind(&me.node)
    .bind(&me.tab)
    .bind(at)
    .bind(at)
    .bind(INBOX_ID)
    .execute(&state.db)
    .await?;
    state.changed(Changed::Cards);
    crate::reports::current(&state.db, INBOX_ID).await?.ok_or_else(|| AppError::Unavailable("no sample report".into()))
}

/// `POST /api/v1/inbox/samples`, for the empty Inbox's "Try it with sample mail".
pub async fn samples_load(State(state): State<AppState>, _owner: Owner) -> AppResult<Json<Report>> {
    Ok(Json(load(&state).await?))
}

/// `DELETE /api/v1/inbox/samples`, for the sample report's "Clear samples".
pub async fn samples_clear(State(state): State<AppState>, _owner: Owner) -> AppResult<Json<serde_json::Value>> {
    clear(&state).await?;
    Ok(Json(json!({})))
}

/// `DELETE /inbox/samples`: every sample card and report goes, from the Inbox and History alike.
pub async fn clear(state: &AppState) -> AppResult<()> {
    clear_in(&state.db).await?;
    state.changed(Changed::Cards);
    Ok(())
}

/// Before an agent writes the Inbox's report: the samples go, so a real report never sits beside them. A report on
/// any other document (Work, a second Inbox-kind one) leaves them.
pub async fn make_way(db: &Db, doc: &Document) -> AppResult<()> {
    if doc.id == INBOX_ID { clear_in(db).await } else { Ok(()) }
}

/// Refuses (409) anything for an agent about a sample card: there's no agent to get it, and nothing may wait or retry.
pub async fn refuse_card(db: &Db, card_id: i64) -> AppResult<()> {
    let sample: Option<(bool,)> =
        sqlx::query_as("SELECT sample FROM cards WHERE id = ?").bind(card_id).fetch_optional(db).await?;
    if sample.is_some_and(|(s,)| s) { Err(AppError::Conflict(NO_CHANGES.into())) } else { Ok(()) }
}

async fn clear_in(db: &Db) -> AppResult<()> {
    const CARDS: &str = "(SELECT id FROM cards WHERE sample = 1)";
    const REPORTS: &str = "(SELECT id FROM reports WHERE sample = 1)";
    let statements = [
        // A batch with nothing but samples in it goes with them.
        format!(
            "DELETE FROM decision_batches WHERE id IN (SELECT batch FROM decisions WHERE card_id IN {CARDS}) \
             AND NOT EXISTS (SELECT 1 FROM decisions d JOIN cards c ON c.id = d.card_id \
                             WHERE d.batch = decision_batches.id AND c.sample = 0)"
        ),
        format!("DELETE FROM decisions WHERE card_id IN {CARDS}"),
        format!("DELETE FROM actions WHERE card_id IN {CARDS}"),
        format!("DELETE FROM comments WHERE target_type = 'card' AND target_id IN {CARDS}"),
        format!("DELETE FROM thread_links WHERE card_id IN {CARDS}"),
        format!("DELETE FROM later WHERE account = '{ACCOUNT}' AND thread_key LIKE 'sample-%'"),
        "DELETE FROM cards WHERE sample = 1".to_string(),
        format!("DELETE FROM report_answers WHERE report_id IN {REPORTS}"),
        format!("DELETE FROM report_changes WHERE report_id IN {REPORTS}"),
        format!("DELETE FROM report_snapshots WHERE report_id IN {REPORTS}"),
        "DELETE FROM reports WHERE sample = 1".to_string(),
    ];
    let mut tx = crate::db::write_tx(db).await?;
    for sql in statements {
        sqlx::query(sqlx::AssertSqlSafe(sql)).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}

/// When a decision on a sample card is released: the card is done, its actions stopped, and nothing goes to anyone.
/// False for any other card.
pub async fn finish(tx: &mut sqlx::SqliteConnection, card_id: i64, version: i64, now: i64) -> anyhow::Result<bool> {
    let (sample,): (bool,) =
        sqlx::query_as("SELECT sample FROM cards WHERE id = ?").bind(card_id).fetch_one(&mut *tx).await?;
    if !sample {
        return Ok(false);
    }
    sqlx::query(
        "UPDATE actions SET status = 'stopped', outcome = '{\"sample\":true}' \
         WHERE card_id = ? AND card_version = ? AND status IN ('pending', 'released', 'stopped')",
    )
    .bind(card_id)
    .bind(version)
    .execute(&mut *tx)
    .await?;
    // Nothing waits to be taken: an agent's `decisions take` never sees it.
    sqlx::query(
        "UPDATE decisions SET skipped = ? WHERE card_id = ? AND card_version = ? AND released_at IS NOT NULL \
         AND skipped IS NULL",
    )
    .bind(NOTHING_SENT)
    .bind(card_id)
    .bind(version)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE cards SET state = 'done', recheck_note = ?, updated_at = ? WHERE id = ?")
        .bind(NOTHING_SENT)
        .bind(now)
        .bind(card_id)
        .execute(&mut *tx)
        .await?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use quietdeck_types::report::ReportSet;

    async fn count(db: &Db, sql: &str) -> i64 {
        sqlx::query_as::<_, (i64,)>(sqlx::AssertSqlSafe(sql.to_string())).fetch_one(db).await.unwrap().0
    }

    fn agent() -> SessionRef {
        SessionRef { node: "laptop".into(), tab: "triage".into(), session_id: Some("s1".into()) }
    }

    async fn real_report(state: &AppState) -> Report {
        let set = ReportSet {
            markdown: "# Needs you\n\nNothing yet.\n".into(),
            base: None,
            new: true,
            change: None,
            allow_shrink: false,
        };
        crate::reports::set(state, &agent(), &crate::reports::inbox(&state.db).await.unwrap(), set).await.unwrap()
    }

    /// Approve All on the report, with its undo window over.
    async fn approve_all(state: &AppState, r: &Report) -> Vec<crate::store::decisions::Waiting> {
        let req = quietdeck_types::decision::ApproveReport {
            report_id: r.id,
            report_version: r.version,
            timeline: vec![],
            on_screen: None,
        };
        let a = crate::ops::approve_report(state, req).await.unwrap();
        assert_eq!(a.cards.len(), 3, "every sample is approved: {:?}", a.skipped);
        sqlx::query("UPDATE decision_batches SET release_after = 0").execute(&state.db).await.unwrap();
        crate::store::decisions::release_due(&state.db).await.unwrap()
    }

    #[tokio::test]
    async fn the_empty_inbox_loads_samples_once_and_names_every_card() {
        let state = AppState::for_tests().await;
        let r = load(&state).await.unwrap();
        assert_eq!(r.sample, Some(true));
        assert!(r.markdown.starts_with("These are samples"));
        assert_eq!(quietdeck_types::report::default_cards(&r.markdown).0.len(), 3);
        assert!(r.cards_not_in_report.is_empty());
        assert_eq!(load(&state).await.unwrap().id, r.id, "loading again gives the same report");
        assert_eq!(count(&state.db, "SELECT COUNT(*) FROM cards WHERE sample = 1").await, 3);
        let inbox = crate::ops::inbox(&state, None).await.unwrap();
        assert_eq!((inbox.actions.len(), inbox.archive_list.len()), (2, 1));
    }

    #[tokio::test]
    async fn samples_never_go_over_a_real_report() {
        let state = AppState::for_tests().await;
        let real = real_report(&state).await;
        assert_eq!(real.sample, None, "a real report doesn't say sample at all");
        assert!(matches!(load(&state).await, Err(AppError::Conflict(_))));
        assert_eq!(count(&state.db, "SELECT COUNT(*) FROM cards").await, 0);
    }

    #[tokio::test]
    async fn approving_samples_finishes_them_without_an_agent() {
        let state = AppState::for_tests().await;
        let r = load(&state).await.unwrap();
        let waiting = approve_all(&state, &r).await;
        assert!(waiting.is_empty(), "no agent or runner is told: {waiting:?}");
        let after = crate::reports::current(&state.db, INBOX_ID).await.unwrap().unwrap();
        // Approved, so each default gets its check, though nothing was sent (sc-11157).
        let named = quietdeck_types::report::default_cards(&after.markdown).0;
        assert_eq!(crate::store::cards::marks_of(&state.db, &named).await.unwrap(), (named.clone(), vec![]));
        for id in named {
            let card = crate::store::cards::get(&state.db, id).await.unwrap().unwrap();
            assert_eq!(card.state, CardState::Done);
            assert_eq!(card.recheck_note.as_deref(), Some(NOTHING_SENT));
            assert!(card.action_records.iter().all(|a| a.status == quietdeck_types::card::ActionStatus::Stopped));
        }
        assert!(!crate::store::decisions::running(&state.db).await.unwrap());
        let taken = crate::store::decisions::take(&state.db, &poster()).await.unwrap();
        assert!(taken.is_empty(), "nothing waits to be taken");
    }

    #[tokio::test]
    async fn clear_removes_samples_from_the_inbox_and_history() {
        let state = AppState::for_tests().await;
        let r = load(&state).await.unwrap();
        approve_all(&state, &r).await;
        assert_eq!(count(&state.db, "SELECT COUNT(*) FROM report_snapshots").await, 1);
        clear(&state).await.unwrap();
        assert!(crate::reports::current(&state.db, INBOX_ID).await.unwrap().is_none());
        for table in ["cards", "actions", "decisions", "decision_batches", "reports", "report_snapshots"] {
            assert_eq!(count(&state.db, &format!("SELECT COUNT(*) FROM {table}")).await, 0, "{table}");
        }
        load(&state).await.unwrap();
    }

    #[tokio::test]
    async fn the_first_real_report_clears_the_samples() {
        let state = AppState::for_tests().await;
        load(&state).await.unwrap();
        let real = real_report(&state).await;
        assert_eq!(real.sample, None);
        assert_eq!(count(&state.db, "SELECT COUNT(*) FROM cards").await, 0);
        assert_eq!(count(&state.db, "SELECT COUNT(*) FROM reports").await, 1);
    }

    #[tokio::test]
    async fn samples_refuse_changes_comments_chat_and_adjustments() {
        let state = AppState::for_tests().await;
        let r = load(&state).await.unwrap();
        let ids = quietdeck_types::report::default_cards(&r.markdown).0;
        let refused = |e: AppError| matches!(e, AppError::Conflict(m) if m == NO_CHANGES);
        let change = quietdeck_types::report::ReportAnswerAdd {
            report_id: r.id,
            report_version: r.version,
            control: format!("cards:c_{}", ids[0]),
            kind: quietdeck_types::report::AnswerKind::Change,
            about: "Reply that Friday at 12:30 works".into(),
            value: "Say 1pm instead".into(),
            cards: None,
        };
        assert!(refused(crate::reports::answer(&state, change).await.unwrap_err()));
        let chat = quietdeck_types::report::ReportChat { text: "hello".into() };
        let inbox = crate::reports::inbox(&state.db).await.unwrap();
        assert!(refused(crate::reports::chat(&state, &inbox, chat).await.unwrap_err()));
        let target = quietdeck_types::timeline::CommentTarget::Card(ids[1]);
        assert!(refused(crate::store::comments::add(&state.db, target, "why?", None).await.unwrap_err()));
        let adjust = quietdeck_types::decision::ApproveAll {
            cards: vec![quietdeck_types::decision::CardDecision {
                card_id: ids[2],
                version: 1,
                kind: quietdeck_types::card::DecisionKind::Adjust,
                fields: None,
                text: Some("keep it".into()),
            }],
            timeline: vec![],
            single: Some(true),
            on_screen: None,
        };
        assert!(refused(crate::store::decisions::approve_all(&state.db, &adjust, 0).await.unwrap_err()));
        for table in ["report_answers", "comments", "decisions", "decision_batches"] {
            assert_eq!(count(&state.db, &format!("SELECT COUNT(*) FROM {table}")).await, 0, "{table}: nothing queued");
        }
    }

    #[tokio::test]
    async fn a_report_on_work_or_another_document_leaves_the_samples() {
        let state = AppState::for_tests().await;
        load(&state).await.unwrap();
        for (slug, kind) in [
            ("work", quietdeck_types::document::DocumentKind::Work),
            ("team", quietdeck_types::document::DocumentKind::Inbox),
        ] {
            let add = quietdeck_types::document::DocumentAdd {
                slug: slug.into(),
                name: slug.into(),
                tab: slug.into(),
                kind,
                writer_node: Some("laptop".into()),
                writer_tab: Some(slug.into()),
                position: None,
            };
            let doc = crate::documents::add(&state, add).await.unwrap();
            let set = ReportSet {
                markdown: "# Status\n\nAll quiet.\n".into(),
                base: None,
                new: false,
                change: None,
                allow_shrink: false,
            };
            let writer = SessionRef { node: "laptop".into(), tab: slug.into(), session_id: None };
            crate::reports::set(&state, &writer, &doc, set).await.unwrap();
            assert_eq!(count(&state.db, "SELECT COUNT(*) FROM cards WHERE sample = 1").await, 3, "{slug}");
            assert!(crate::reports::current(&state.db, INBOX_ID).await.unwrap().unwrap().sample == Some(true));
        }
    }
}
