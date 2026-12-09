//! Which mark a default gets for each way its card can be resolved (sc-11157): the green check only once the card's
//! actions were carried out after an approval, the neutral "Closed" mark for every other resolve route, and neither
//! while something is still waiting or running.
use super::*;
use quietdeck_types::card::{ActionReport, ActionResult, CardResolution};
use serde_json::json;

fn agent() -> SessionRef {
    SessionRef { node: "server".into(), tab: "email triage".into(), session_id: Some("s1".into()) }
}

async fn post(db: &Db, thread: &str, state: CardState) -> Card {
    let input: quietdeck_types::card::CardInput =
        serde_json::from_value(json!({"account": "personal", "thread_key": thread,
        "subject": "Invoice", "summary": "s", "section": "actions", "reason": "r",
        "actions": [{"type": "archive", "account": "personal", "thread_id": thread}]}))
        .unwrap();
    cards::add(db, &agent(), &input, state, None).await.unwrap().card
}

async fn approve_now(db: &Db, card: &Card) {
    let d =
        CardDecision { card_id: card.id, version: card.version, kind: DecisionKind::Approve, fields: None, text: None };
    approve_all(db, &ApproveAll { cards: vec![d], timeline: vec![], single: None, on_screen: None }, 0).await.unwrap();
    release_due(db).await.unwrap();
}

/// The agent takes the one released card and starts its action, which is returned for a report.
async fn take_and_start(db: &Db) -> i64 {
    let taken = take(db, &agent()).await.unwrap();
    let id = taken[0].actions[0].id;
    start(db, &agent(), RunBy::Agent, id).await.unwrap();
    id
}

async fn report_one(db: &Db, id: i64, result: ActionResult) {
    report(db, &agent(), RunBy::Agent, &[ActionReport { action_id: id, result }]).await.unwrap();
}

/// The mark the Inbox would draw for this one card.
async fn mark(db: &Db, id: i64) -> &'static str {
    let (finished, closed) = cards::marks_of(db, &[id]).await.unwrap();
    match (finished.as_slice(), closed.as_slice()) {
        ([], []) => "none",
        ([_], []) => "check",
        ([], [_]) => "closed",
        _ => panic!("card {id} is both finished and closed"),
    }
}

#[tokio::test]
async fn approved_and_carried_out_is_the_only_route_to_the_check() {
    let db = crate::db::memory().await;
    let c = post(&db, "t1", CardState::Open).await;
    assert_eq!(mark(&db, c.id).await, "none", "waiting for him");
    approve_now(&db, &c).await;
    assert_eq!(mark(&db, c.id).await, "none", "approved, not yet run");
    let id = take_and_start(&db).await;
    assert_eq!(mark(&db, c.id).await, "none", "still running");
    report_one(&db, id, ActionResult::Done { outcome: None }).await;
    let c = cards::get(&db, c.id).await.unwrap().unwrap();
    assert_eq!(c.state, CardState::Done);
    assert_eq!(mark(&db, c.id).await, "check");
}

#[tokio::test]
async fn a_rule_gets_the_check_only_once_its_actions_finished() {
    let db = crate::db::memory().await;
    let c = post(&db, "t1", CardState::Automatic).await;
    release_automatic(&db, c.id, c.version, 0, 0).await.unwrap();
    assert_eq!(mark(&db, c.id).await, "none", "released to the agent, still automatic");
    let id = take_and_start(&db).await;
    assert_eq!(mark(&db, c.id).await, "none", "running");
    report_one(&db, id, ActionResult::Done { outcome: None }).await;
    assert_eq!(mark(&db, c.id).await, "check");
}

#[tokio::test]
async fn archived_in_gmail_is_closed_whether_or_not_it_was_approved() {
    let db = crate::db::memory().await;
    // The agent's recheck, or the deck seeing the thread leave the inbox (both set 'done' with no action run).
    let never = post(&db, "t1", CardState::Open).await;
    cards::resolve(&db, never.id, &CardResolution::ArchivedInGmail).await.unwrap();
    assert_eq!(cards::get(&db, never.id).await.unwrap().unwrap().state, CardState::Done);
    assert_eq!(mark(&db, never.id).await, "closed");
    // Approved, then archived in Gmail before the agent ran it: its action is stopped, not done.
    let approved = post(&db, "t2", CardState::Open).await;
    approve_now(&db, &approved).await;
    cards::resolve(&db, approved.id, &CardResolution::ArchivedInGmail).await.unwrap();
    assert_eq!(mark(&db, approved.id).await, "closed");
}

#[tokio::test]
async fn handled_elsewhere_is_closed_on_every_route() {
    let db = crate::db::memory().await;
    let elsewhere = |note: &str| CardResolution::HandledElsewhere { note: note.into() };
    // He answered the thread in Gmail.
    let replied = post(&db, "t1", CardState::Open).await;
    cards::resolve(&db, replied.id, &elsewhere("you replied at 14:20")).await.unwrap();
    assert_eq!(mark(&db, replied.id).await, "closed");
    // Approve All then marks the "handled elsewhere" line seen: a released approval, but nothing was carried out.
    approve_now(&db, &cards::get(&db, replied.id).await.unwrap().unwrap()).await;
    assert_eq!(mark(&db, replied.id).await, "closed", "seen isn't done");
    // He dismissed it (POST /cards/{id}/dismiss).
    let dismissed = post(&db, "t2", CardState::Open).await;
    cards::resolve(&db, dismissed.id, &elsewhere("He dismissed it without acting on it.")).await.unwrap();
    assert_eq!(mark(&db, dismissed.id).await, "closed");
    // Approved and handed to the agent, then resolved another way (a close card whose session had already ended,
    // the overseer's watch): before sc-11157 the released approval alone drew the check.
    let handed = post(&db, "t3", CardState::Open).await;
    approve_now(&db, &handed).await;
    take(&db, &agent()).await.unwrap();
    cards::resolve(&db, handed.id, &elsewhere("Its session had already ended, so there was nothing to close."))
        .await
        .unwrap();
    assert_eq!(mark(&db, handed.id).await, "closed");
}

#[tokio::test]
async fn a_failed_action_never_gets_the_check() {
    let db = crate::db::memory().await;
    let c = post(&db, "t1", CardState::Open).await;
    approve_now(&db, &c).await;
    let id = take_and_start(&db).await;
    report_one(&db, id, ActionResult::Failed { error: "429".into() }).await;
    assert_eq!(mark(&db, c.id).await, "none", "failed: the red mark, from the card's own state");
    // Then archived in Gmail by hand: closed, since the action never ran.
    sqlx::query("UPDATE cards SET state = 'done' WHERE id = ?").bind(c.id).execute(&db).await.unwrap();
    assert_eq!(mark(&db, c.id).await, "closed");
}
