use super::*;
use quietdeck_types::card::CardInput;
use serde_json::json;

mod marks;

fn agent() -> SessionRef {
    SessionRef { node: "server".into(), tab: "email triage".into(), session_id: Some("s1".into()) }
}

fn input(thread: &str, actions: serde_json::Value) -> CardInput {
    serde_json::from_value(json!({"account": "personal", "thread_key": thread, "subject": "Invoice",
        "summary": "s", "section": "actions", "reason": "r", "actions": actions}))
    .unwrap()
}

fn archive(thread: &str) -> serde_json::Value {
    json!([{"type": "archive", "account": "personal", "thread_id": thread}])
}

async fn post(db: &Db, thread: &str) -> Card {
    cards::add(db, &agent(), &input(thread, archive(thread)), CardState::Open, None).await.unwrap().card
}

fn approve(card: &Card) -> CardDecision {
    CardDecision { card_id: card.id, version: card.version, kind: DecisionKind::Approve, fields: None, text: None }
}

async fn approve_now(db: &Db, cards: &[&Card]) -> Approving {
    let req = ApproveAll {
        cards: cards.iter().map(|c| approve(c)).collect(),
        timeline: vec![],
        single: None,
        on_screen: None,
    };
    let a = approve_all(db, &req, 0).await.unwrap();
    release_due(db).await.unwrap();
    a
}

#[tokio::test]
async fn a_card_in_the_undo_window_says_so_until_released_or_undone() {
    let db = crate::db::memory().await;
    let card = post(&db, "t1").await;
    assert_eq!(card.pending, None);
    let req = ApproveAll { cards: vec![approve(&card)], timeline: vec![], single: None, on_screen: None };
    let a = approve_all(&db, &req, 60).await.unwrap();
    let pending = cards::get(&db, card.id).await.unwrap().unwrap().pending.expect("pending in the window");
    assert_eq!((pending.kind, pending.batch.as_str()), (DecisionKind::Approve, a.batch.as_str()));
    undo(&db, &a.batch).await.unwrap();
    assert_eq!(cards::get(&db, card.id).await.unwrap().unwrap().pending, None);

    let a = approve_all(&db, &req, 0).await.unwrap();
    release_due(&db).await.unwrap();
    assert_eq!(cards::get(&db, card.id).await.unwrap().unwrap().pending, None, "released: {}", a.batch);
}

#[tokio::test]
async fn approving_a_default_closes_its_no_action_keep_in_inbox_cards() {
    let db = crate::db::memory().await;
    let fwd = post(&db, "t1").await;
    // Staying in the inbox: posted under actions, with nothing to run (c_255 and c_256 on 27 Nov).
    let mut evidence = input("t2", json!([]));
    evidence.keep_in_inbox = true;
    cards::add(&db, &agent(), &evidence, CardState::Open, None).await.unwrap();
    // Posted again (version 2), as triage does when it rewrites a card.
    let kept = cards::add(&db, &agent(), &evidence, CardState::Open, None).await.unwrap().card;
    assert_eq!(kept.version, 2);
    let req = ApproveAll {
        cards: vec![approve(&fwd), approve(&kept)],
        timeline: vec![],
        single: Some(true),
        on_screen: None,
    };
    let a = approve_all(&db, &req, 0).await.unwrap();
    assert!(a.skipped.is_empty(), "{:?}", a.skipped);
    release_due(&db).await.unwrap();
    assert_eq!(cards::get(&db, kept.id).await.unwrap().unwrap().state, CardState::Done);
    let open: Vec<i64> = cards::inbox(&db, None).await.unwrap().iter().map(|c| c.id).collect();
    assert!(!open.contains(&kept.id), "{open:?}");
}

#[tokio::test]
async fn the_deck_carries_out_watch_actions_itself_and_the_rest_go_to_the_agent() {
    let db = crate::db::memory().await;
    let watch = json!({"type": "watch", "account": "personal", "thread_id": "t1", "on": true});
    let only = cards::add(&db, &agent(), &input("t1", json!([watch])), CardState::Open, None).await.unwrap().card;
    let mut both_actions = archive("t2");
    both_actions
        .as_array_mut()
        .unwrap()
        .push(json!({"type": "watch", "account": "personal", "thread_id": "t2", "on": true}));
    let both = cards::add(&db, &agent(), &input("t2", both_actions), CardState::Open, None).await.unwrap().card;
    approve_now(&db, &[&only, &both]).await;
    assert_eq!(cards::get(&db, only.id).await.unwrap().unwrap().state, CardState::Done);
    assert_eq!(cards::get(&db, both.id).await.unwrap().unwrap().state, CardState::Approved);
    let watched = crate::pings::watches(&db, false).await.unwrap();
    assert_eq!(watched.iter().map(|w| w.thread_key.as_str()).collect::<Vec<_>>(), ["t2", "t1"]);
    assert_eq!(watched[0].subject.as_deref(), Some("Invoice"));
    // The agent has only the archive left to run: the watches are done.
    let taken = take(&db, &agent()).await.unwrap();
    let statuses = |id: i64| -> Vec<ActionStatus> {
        taken.iter().find(|r| r.card.id == id).unwrap().actions.iter().map(|a| a.status).collect()
    };
    assert_eq!(statuses(both.id), [ActionStatus::Released, ActionStatus::Done]);
    assert_eq!(statuses(only.id), [ActionStatus::Done]);
}

#[tokio::test]
async fn nothing_is_released_during_the_undo_window_and_undo_cancels_it() {
    let db = crate::db::memory().await;
    let c = post(&db, "t1").await;
    let a =
        approve_all(&db, &ApproveAll { cards: vec![approve(&c)], timeline: vec![], single: None, on_screen: None }, 60)
            .await
            .unwrap();
    assert_eq!(a.cards, vec![c.id]);
    assert!(release_due(&db).await.unwrap().is_empty());
    assert!(take(&db, &agent()).await.unwrap().is_empty());
    undo(&db, &a.batch).await.unwrap();
    assert!(matches!(undo(&db, &a.batch).await, Err(AppError::NotFound(_))));
    assert_eq!(cards::get(&db, c.id).await.unwrap().unwrap().state, CardState::Open);
}

#[tokio::test]
async fn the_watchdog_hands_stuck_work_to_the_agent() {
    let db = crate::db::memory().await;
    let runner = SessionRef { session_id: None, ..agent() };
    // Claimed by the runner, one action started, never reported.
    let c = post(&db, "t1").await;
    approve_all(&db, &ApproveAll { cards: vec![approve(&c)], timeline: vec![], single: None, on_screen: None }, 0)
        .await
        .unwrap();
    release_due(&db).await.unwrap();
    let taken = runner_take(&db, &runner).await.unwrap();
    runner_sort(&db, &runner, &[taken[0].decision.id], &[]).await.unwrap();
    start(&db, &runner, RunBy::Runner, c.action_records[0].id).await.unwrap();
    // Released, and nothing took it.
    let d = post(&db, "t2").await;
    approve_all(&db, &ApproveAll { cards: vec![approve(&d)], timeline: vec![], single: None, on_screen: None }, 0)
        .await
        .unwrap();
    release_due(&db).await.unwrap();

    assert!(unstick(&db, now_ms(), 600_000, 300_000).await.unwrap().is_empty(), "not stuck yet");
    let later = now_ms() + 11 * 60_000;
    let stuck = unstick(&db, later, 600_000, 300_000).await.unwrap();
    assert_eq!(stuck.len(), 2);
    assert!(stuck.iter().any(|s| s.card_id == c.id && s.reason.contains("started its archive and never reported")));
    assert!(stuck.iter().any(|s| s.card_id == d.id && s.reason.contains("nothing took it")));
    assert_eq!(cards::get(&db, c.id).await.unwrap().unwrap().state, CardState::HandedOff);
    // The agent takes both, with the reasons, and the runner no longer sees them.
    let mine = take(&db, &agent()).await.unwrap();
    assert_eq!(mine.len(), 2);
    assert!(mine.iter().all(|r| r.handoff_reason.is_some()));
    assert!(runner_take(&db, &runner).await.unwrap().is_empty());
    assert!(unstick(&db, later, 600_000, 300_000).await.unwrap().is_empty(), "handed over once");
}

#[tokio::test]
async fn a_renamed_session_still_gets_its_released_cards() {
    let db = crate::db::memory().await;
    let c = post(&db, "t1").await;
    approve_all(&db, &ApproveAll { cards: vec![approve(&c)], timeline: vec![], single: None, on_screen: None }, 0)
        .await
        .unwrap();
    release_due(&db).await.unwrap();
    let renamed = SessionRef { tab: "quietdeck triage".into(), ..agent() };
    assert!(runner_take(&db, &renamed).await.unwrap().is_empty(), "the bug: cards keep the old tab name");
    let moved = crate::store::sessions::follow_rename(&db, "server", "s1", "quietdeck triage").await.unwrap();
    assert_eq!(moved, 1);
    assert_eq!(runner_take(&db, &renamed).await.unwrap().len(), 1);
    assert_eq!(crate::store::sessions::follow_rename(&db, "server", "s1", "quietdeck triage").await.unwrap(), 0);
}

#[tokio::test]
async fn approve_all_leaves_out_what_changed_just_before_the_click() {
    let db = crate::db::memory().await;
    let c = post(&db, "t1").await;
    let req = ApproveAll { cards: vec![approve(&c)], timeline: vec![], single: None, on_screen: None };
    let a = approve_all_settling(&db, &req, 60, Settle { on_screen_ms: 10_000, off_screen_ms: 10_000 }).await.unwrap();
    assert!(a.cards.is_empty());
    assert!(a.skipped[0].reason.contains("before you clicked: read it, then approve it"), "{:?}", a.skipped);
    // Seen long enough: approved.
    sqlx::query("UPDATE cards SET updated_at = updated_at - 60000").execute(&db).await.unwrap();
    assert_eq!(
        approve_all_settling(&db, &req, 60, Settle { on_screen_ms: 10_000, off_screen_ms: 10_000 })
            .await
            .unwrap()
            .cards,
        vec![c.id]
    );
}

#[tokio::test]
async fn a_change_he_could_see_on_screen_settles_in_a_second() {
    let db = crate::db::memory().await;
    let shown = post(&db, "t1").await;
    let hidden = post(&db, "t2").await;
    // Both changed two seconds before the click (3 Dec 2026: "i did see them").
    sqlx::query("UPDATE cards SET updated_at = ?").bind(now_ms() - 2_000).execute(&db).await.unwrap();
    let req = ApproveAll {
        cards: vec![approve(&shown), approve(&hidden)],
        timeline: vec![],
        single: None,
        on_screen: Some(vec![shown.id]),
    };
    let settle = Settle { on_screen_ms: 1_000, off_screen_ms: 5_000 };
    let a = approve_all_settling(&db, &req, 60, settle).await.unwrap();
    assert_eq!(a.cards, vec![shown.id], "on screen: a second is enough");
    assert_eq!(a.skipped.len(), 1);
    assert_eq!(a.skipped[0].card_id, hidden.id, "off screen: five seconds");
}

#[tokio::test]
async fn a_default_that_just_changed_on_the_report_waits_too() {
    let db = crate::db::memory().await;
    let c = post(&db, "t1").await;
    sqlx::query("UPDATE cards SET updated_at = updated_at - 60000").execute(&db).await.unwrap();
    sqlx::query(
        "INSERT INTO reports (markdown, posted_node, posted_tab, created_at, updated_at) VALUES ('x', 'n', 't', 0, 0)",
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::query("INSERT INTO report_changes (report_id, version, summary, cards, at) VALUES (1, 2, 'Changed', ?, ?)")
        .bind(format!("[{}]", c.id))
        .bind(now_ms())
        .execute(&db)
        .await
        .unwrap();
    let req = ApproveAll { cards: vec![approve(&c)], timeline: vec![], single: None, on_screen: None };
    assert!(
        approve_all_settling(&db, &req, 60, Settle { on_screen_ms: 10_000, off_screen_ms: 10_000 })
            .await
            .unwrap()
            .cards
            .is_empty()
    );
}

#[tokio::test]
async fn released_decisions_go_to_the_posting_agent_only() {
    let db = crate::db::memory().await;
    let c = post(&db, "t1").await;
    let req = ApproveAll { cards: vec![approve(&c)], timeline: vec![], single: None, on_screen: None };
    approve_all(&db, &req, 0).await.unwrap();
    let waiting = release_due(&db).await.unwrap();
    assert_eq!(waiting, vec![Waiting { node: "server".into(), tab: "email triage".into(), decisions: 1 }]);
    let other = SessionRef { node: "laptop".into(), tab: "api".into(), session_id: None };
    assert!(take(&db, &other).await.unwrap().is_empty());
    let action_id = c.action_records[0].id;
    assert!(matches!(start(&db, &other, RunBy::Agent, action_id).await, Err(AppError::Forbidden(_))));
    let taken = take(&db, &agent()).await.unwrap();
    assert_eq!(taken.len(), 1);
    assert_eq!(taken[0].actions[0].status, ActionStatus::Released);
    assert!(take(&db, &agent()).await.unwrap().is_empty(), "taken once");
}

#[tokio::test]
async fn an_approval_of_one_version_never_releases_the_next() {
    let db = crate::db::memory().await;
    let v1 = post(&db, "t1").await;
    approve_all(&db, &ApproveAll { cards: vec![approve(&v1)], timeline: vec![], single: None, on_screen: None }, 60)
        .await
        .unwrap();
    let v2 = post(&db, "t1").await;
    assert_eq!(v2.version, 2);
    sqlx::query("UPDATE decision_batches SET release_after = 0").execute(&db).await.unwrap();
    assert!(release_due(&db).await.unwrap().is_empty());
    let card = cards::get(&db, v1.id).await.unwrap().unwrap();
    assert_eq!(card.state, CardState::Open);
    assert_eq!(card.action_records[0].status, ActionStatus::Pending);
    // And a stale version on screen is skipped up front.
    let a =
        approve_all(&db, &ApproveAll { cards: vec![approve(&v1)], timeline: vec![], single: None, on_screen: None }, 0)
            .await
            .unwrap();
    assert!(a.cards.is_empty());
    assert!(a.skipped[0].reason.contains("version 2"));
    assert!(approving(&db).await.unwrap().is_none(), "nothing approved leaves no batch to undo");
}

#[tokio::test]
async fn a_thread_left_for_later_comes_back_with_move_up() {
    let db = crate::db::memory().await;
    let c = post(&db, "t1").await;
    let later = decide(&db, c.id, &Decide { version: 1, kind: DecisionKind::Later, text: None }).await.unwrap();
    assert_eq!(later.state, CardState::Later);
    assert_eq!(later.action_records[0].status, ActionStatus::Stopped);
    let back = decide(&db, c.id, &Decide { version: 1, kind: DecisionKind::MoveUp, text: None }).await.unwrap();
    assert_eq!(back.state, CardState::Open);
    assert_eq!(back.input.section, CardSection::Actions);
    assert_eq!(back.action_records[0].status, ActionStatus::Pending);
    let left: Option<(i64,)> = sqlx::query_as("SELECT 1 FROM later").fetch_optional(&db).await.unwrap();
    assert!(left.is_none(), "the thread is no longer left for later");
    // And it can be approved like any other card.
    let a = approve_all(
        &db,
        &ApproveAll { cards: vec![approve(&back)], timeline: vec![], single: None, on_screen: None },
        60,
    )
    .await
    .unwrap();
    assert_eq!(a.cards, vec![c.id]);
}

#[tokio::test]
async fn start_then_report_finishes_the_card() {
    let db = crate::db::memory().await;
    let c = post(&db, "t1").await;
    approve_now(&db, &[&c]).await;
    let taken = take(&db, &agent()).await.unwrap();
    let id = taken[0].actions[0].id;
    let r = report(
        &db,
        &agent(),
        RunBy::Agent,
        &[ActionReport { action_id: id, result: ActionResult::Done { outcome: None } }],
    )
    .await
    .unwrap();
    assert!(r[0].error.as_deref().unwrap().contains("not started"), "a report needs a start first");
    assert_eq!(start(&db, &agent(), RunBy::Agent, id).await.unwrap().status, ActionStatus::Started);
    assert_eq!(cards::get(&db, c.id).await.unwrap().unwrap().state, CardState::Executing);
    let r = report(
        &db,
        &agent(),
        RunBy::Agent,
        &[ActionReport { action_id: id, result: ActionResult::Done { outcome: None } }],
    )
    .await
    .unwrap();
    assert_eq!(r[0].error, None);
    assert_eq!(cards::get(&db, c.id).await.unwrap().unwrap().state, CardState::Done);
}

#[tokio::test]
async fn stop_refuses_start_and_returns_the_card_to_actions() {
    let db = crate::db::memory().await;
    let c = post(&db, "t1").await;
    approve_now(&db, &[&c]).await;
    let id = c.action_records[0].id;
    let s = stop(&db).await.unwrap();
    assert_eq!(s.actions, 1);
    assert!(
        matches!(start(&db, &agent(), RunBy::Agent, id).await, Err(AppError::Conflict(m)) if m.contains("stopped"))
    );
    assert_eq!(cards::get(&db, c.id).await.unwrap().unwrap().state, CardState::Open);
    // Another Approve All releases it again.
    let c = cards::get(&db, c.id).await.unwrap().unwrap();
    approve_now(&db, &[&c]).await;
    assert_eq!(start(&db, &agent(), RunBy::Agent, id).await.unwrap().status, ActionStatus::Started);
}

#[tokio::test]
async fn stop_cancels_batches_in_their_undo_window() {
    let db = crate::db::memory().await;
    let c = post(&db, "t1").await;
    approve_all(&db, &ApproveAll { cards: vec![approve(&c)], timeline: vec![], single: None, on_screen: None }, 60)
        .await
        .unwrap();
    assert_eq!(stop(&db).await.unwrap().decisions, 1);
    sqlx::query("UPDATE decision_batches SET release_after = 0").execute(&db).await.unwrap();
    assert!(release_due(&db).await.unwrap().is_empty());
}

#[tokio::test]
async fn a_failed_action_keeps_the_card_for_retry() {
    let db = crate::db::memory().await;
    let c = post(&db, "t1").await;
    approve_now(&db, &[&c]).await;
    take(&db, &agent()).await.unwrap();
    let id = c.action_records[0].id;
    start(&db, &agent(), RunBy::Agent, id).await.unwrap();
    let failed = ActionResult::Failed { error: "Executor error 401".into() };
    report(&db, &agent(), RunBy::Agent, &[ActionReport { action_id: id, result: failed }]).await.unwrap();
    let card = cards::get(&db, c.id).await.unwrap().unwrap();
    assert_eq!(card.state, CardState::Failed);
    assert_eq!(card.action_records[0].error.as_deref(), Some("Executor error 401"));
    retry(&db, c.id).await.unwrap();
    release_due(&db).await.unwrap();
    assert_eq!(take(&db, &agent()).await.unwrap().len(), 1);
    assert_eq!(start(&db, &agent(), RunBy::Agent, id).await.unwrap().status, ActionStatus::Started);
}

#[tokio::test]
async fn edits_replace_the_proposed_actions() {
    let db = crate::db::memory().await;
    let c = post(&db, "t1").await;
    let fields: Vec<quietdeck_types::Action> = serde_json::from_value(json!([
        {"type": "mark_read", "account": "personal", "thread_id": "t1"},
        {"type": "archive", "account": "personal", "thread_id": "t1"}]))
    .unwrap();
    let d = CardDecision { card_id: c.id, version: 1, kind: DecisionKind::Edit, fields: Some(fields), text: None };
    approve_all(&db, &ApproveAll { cards: vec![d], timeline: vec![], single: None, on_screen: None }, 0).await.unwrap();
    release_due(&db).await.unwrap();
    let taken = take(&db, &agent()).await.unwrap();
    assert_eq!(taken[0].actions.len(), 2);
    assert_eq!(taken[0].actions[0].action.action_type().as_str(), "mark_read");
}

#[tokio::test]
async fn an_adjustment_goes_to_the_agent_and_the_card_revises() {
    let db = crate::db::memory().await;
    let c = post(&db, "t1").await;
    let d = CardDecision {
        card_id: c.id,
        version: 1,
        kind: DecisionKind::Adjust,
        fields: None,
        text: Some("forward it to the api tab instead".into()),
    };
    approve_all(&db, &ApproveAll { cards: vec![d], timeline: vec![], single: None, on_screen: None }, 0).await.unwrap();
    assert_eq!(release_due(&db).await.unwrap().len(), 1);
    assert_eq!(cards::get(&db, c.id).await.unwrap().unwrap().state, CardState::Revising);
    let taken = take(&db, &agent()).await.unwrap();
    assert_eq!(taken[0].decision.text.as_deref(), Some("forward it to the api tab instead"));
    assert_eq!(taken[0].actions[0].status, ActionStatus::Pending, "nothing runs until it's approved again");
    // The agent's new version is an open card again.
    let v2 = post(&db, "t1").await;
    assert_eq!((v2.version, v2.state), (2, CardState::Open));
}

#[tokio::test]
async fn approve_all_skips_what_it_must() {
    let db = crate::db::memory().await;
    let empty = cards::add(&db, &agent(), &input("t2", json!([])), CardState::Open, None).await.unwrap().card;
    let later = post(&db, "t3").await;
    decide(&db, later.id, &Decide { version: 1, kind: DecisionKind::Later, text: None }).await.unwrap();
    let later = cards::get(&db, later.id).await.unwrap().unwrap();
    let a = approve_all(
        &db,
        &ApproveAll { cards: vec![approve(&empty), approve(&later)], timeline: vec![], single: None, on_screen: None },
        3,
    )
    .await
    .unwrap();
    assert_eq!(a.cards, vec![empty.id], "a card with nothing to run is approved, and closes");
    assert_eq!(a.skipped.len(), 1);
}

#[tokio::test]
async fn the_batch_marks_its_timeline_entries_read() {
    let db = crate::db::memory().await;
    let e = crate::store::timeline::add(
        &db,
        quietdeck_types::timeline::EntrySource::Runner,
        None,
        &quietdeck_types::timeline::TimelineAdd {
            kind: quietdeck_types::timeline::TimelineKind::AutoAction,
            account: Some("personal".into()),
            refs: vec![],
            text: "archived a receipt".into(),
        },
    )
    .await
    .unwrap();
    approve_all(&db, &ApproveAll { cards: vec![], timeline: vec![e.id], single: None, on_screen: None }, 0)
        .await
        .unwrap();
    release_due(&db).await.unwrap();
    let read: (Option<i64>,) =
        sqlx::query_as("SELECT read_at FROM timeline_entries WHERE id = ?").bind(e.id).fetch_one(&db).await.unwrap();
    assert!(read.0.is_some());
}

#[tokio::test]
async fn move_down_and_up_change_the_section() {
    let db = crate::db::memory().await;
    let c = post(&db, "t1").await;
    let c = decide(&db, c.id, &Decide { version: 1, kind: DecisionKind::MoveDown, text: None }).await.unwrap();
    assert_eq!(c.input.section, CardSection::ArchiveList);
    let c = decide(&db, c.id, &Decide { version: 1, kind: DecisionKind::MoveUp, text: None }).await.unwrap();
    assert_eq!(c.input.section, CardSection::Actions);
    assert!(take(&db, &agent()).await.unwrap().is_empty(), "moves are never taken");
}

#[tokio::test]
async fn the_runner_claims_and_hands_over_and_neither_side_runs_the_others_actions() {
    use quietdeck_types::node::Handoff;
    let db = crate::db::memory().await;
    let a = post(&db, "t1").await;
    let b = post(&db, "t2").await;
    approve_now(&db, &[&a, &b]).await;
    let taken = runner_take(&db, &agent()).await.unwrap();
    assert_eq!(taken.len(), 2);
    let (da, db_) = (taken[0].decision.id, taken[1].decision.id);
    let handoff = Handoff {
        decision_id: db_,
        reason: "no handler for watch".into(),
        no_handler: Some(quietdeck_types::ActionType::Watch),
    };
    let held = runner_sort(&db, &agent(), &[da], &[handoff]).await.unwrap();
    assert_eq!(held, vec![da]);
    assert!(runner_take(&db, &agent()).await.unwrap().is_empty(), "sorted decisions aren't offered again");

    // The agent gets the hand-off, with its reason, and not the runner's claim.
    let mine = take(&db, &agent()).await.unwrap();
    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0].decision.id, db_);
    assert_eq!(mine[0].handoff_reason.as_deref(), Some("no handler for watch"));
    assert_eq!(cards::get(&db, b.id).await.unwrap().unwrap().state, CardState::HandedOff);

    let runner_action = a.action_records[0].id;
    let agent_action = b.action_records[0].id;
    assert!(matches!(start(&db, &agent(), RunBy::Agent, runner_action).await,
        Err(AppError::Conflict(m)) if m.contains("runner's to run")));
    assert!(matches!(start(&db, &agent(), RunBy::Runner, agent_action).await,
        Err(AppError::Conflict(m)) if m.contains("agent's to run")));
    assert_eq!(start(&db, &agent(), RunBy::Runner, runner_action).await.unwrap().run_by, Some(RunBy::Runner));
    let done = ActionReport { action_id: runner_action, result: ActionResult::Done { outcome: None } };
    let r = report(&db, &agent(), RunBy::Agent, std::slice::from_ref(&done)).await.unwrap();
    assert!(r[0].error.as_deref().unwrap().contains("started by the runner"));
    let r = report(&db, &agent(), RunBy::Runner, &[done]).await.unwrap();
    assert_eq!(r[0].error, None);
    assert_eq!(cards::get(&db, a.id).await.unwrap().unwrap().state, CardState::Done);

    // A handed-off card finishes when the agent reports.
    start(&db, &agent(), RunBy::Agent, agent_action).await.unwrap();
    let done = ActionReport { action_id: agent_action, result: ActionResult::Done { outcome: None } };
    report(&db, &agent(), RunBy::Agent, &[done]).await.unwrap();
    assert_eq!(cards::get(&db, b.id).await.unwrap().unwrap().state, CardState::Done);

    let (count,): (i64,) =
        sqlx::query_as("SELECT count FROM runner_handoff_stats WHERE node = 'server' AND action_type = 'watch'")
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(count, 1);
}

#[tokio::test]
async fn the_runner_takes_only_its_own_agents_cards() {
    let db = crate::db::memory().await;
    let c = post(&db, "t1").await;
    approve_now(&db, &[&c]).await;
    let other = SessionRef { node: "server".into(), tab: "api".into(), session_id: None };
    assert!(runner_take(&db, &other).await.unwrap().is_empty());
    let d = runner_take(&db, &agent()).await.unwrap()[0].decision.id;
    assert!(runner_sort(&db, &other, &[d], &[]).await.unwrap().is_empty(), "another agent's runner can't claim it");
}
