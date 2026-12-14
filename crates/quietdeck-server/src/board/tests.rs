use super::*;

const W: i64 = 30 * MINUTE;

#[test]
fn who_gets_a_check_in() {
    let now = 1_000 * MINUTE;
    // Working with no row, or a stale one: yes. A fresh row, or a recent check-in: no.
    assert!(wants_checkin("working", now - MINUTE, Some(now), None, None, W, now));
    assert!(wants_checkin("working", now - MINUTE, Some(now), Some(now - 31 * MINUTE), None, W, now));
    assert!(!wants_checkin("working", now - MINUTE, Some(now), Some(now - 5 * MINUTE), None, W, now));
    assert!(!wants_checkin("working", now - MINUTE, Some(now), None, Some(now - 10 * MINUTE), W, now));
    // Idle: only while its last real work is under 30 minutes old.
    assert!(wants_checkin("idle", now - 29 * MINUTE, Some(now - 29 * MINUTE), None, None, W, now));
    assert!(!wants_checkin("idle", now - 31 * MINUTE, Some(now - 31 * MINUTE), None, None, W, now));
    // Its status changed a minute ago (answering a check-in), but its last real work is old: no.
    assert!(!wants_checkin("idle", now - MINUTE, Some(now - 40 * MINUTE), None, Some(now - 31 * MINUTE), W, now));
    // Blocked on a prompt: never.
    assert!(!wants_checkin("blocked", now - MINUTE, Some(now), None, None, W, now));
}

#[test]
fn ongoing_and_cleared_rows_are_left_alone() {
    let now = 1_000 * MINUTE;
    assert!(row_is_quiet(true, true, None, None, now), "an ongoing role");
    assert!(!row_is_quiet(false, true, None, None, now), "a task");
    assert!(!row_is_quiet(false, false, None, None, now), "never had a row");
    let c = now - 60 * MINUTE;
    assert!(row_is_quiet(false, false, Some(c), None, now), "cleared an hour ago");
    assert!(row_is_quiet(false, false, Some(c), Some(c - MINUTE), now), "the person's turn was before the clear");
    assert!(!row_is_quiet(false, false, Some(c), Some(c + MINUTE), now), "the person started a turn since");
    assert!(!row_is_quiet(false, false, Some(now - CLEARED_QUIET_MS), None, now), "four hours on");
    assert!(!row_is_quiet(false, true, Some(c), None, now), "set a new row since the clear");
}

#[test]
fn answering_a_check_in_isnt_work() {
    let c = 500 * MINUTE;
    assert!(!is_real_work("working", c + MINUTE, Some(c)), "the answer to it");
    assert!(is_real_work("working", c + 5 * MINUTE, Some(c)), "a turn of its own later");
    assert!(is_real_work("working", c - MINUTE, Some(c)), "a turn that was already going");
    assert!(!is_real_work("idle", c + 5 * MINUTE, None));
}

#[test]
fn rows_are_grouped_and_old_ones_leave() {
    let now = 1_000 * MINUTE;
    assert_eq!(group("blocked", now, None, None, W, now), Some(BoardGroup::Waiting));
    assert_eq!(group("working", now, None, None, W, now), Some(BoardGroup::Working));
    assert_eq!(group("idle", now - 10 * MINUTE, None, None, W, now), Some(BoardGroup::Idle));
    assert_eq!(group("idle", now - MINUTE, Some(now - 40 * MINUTE), None, W, now), None, "only a check-in since");
    assert_eq!(
        group("idle", now - 90 * MINUTE, Some(now - 90 * MINUTE), Some(now - 100 * MINUTE), W, now),
        Some(BoardGroup::Idle),
        "shipped within two hours"
    );
    assert_eq!(group("idle", now - 3 * 60 * MINUTE, None, Some(now - 3 * 60 * MINUTE), W, now), None);
}

#[test]
fn short_forms_become_links() {
    assert_eq!(
        story_link("sc-8123", Some("acme")).unwrap(),
        ("sc-8123".into(), Some("https://app.shortcut.com/acme/story/8123".into()))
    );
    assert_eq!(story_link("8123", None).unwrap(), ("sc-8123".into(), None));
    assert_eq!(story_link("https://app.shortcut.com/acme/story/12/some-title", None).unwrap().0, "sc-12".to_string());
    assert!(story_link("soon", None).is_err());
    assert_eq!(pr_link("o/r#412").unwrap(), ("o/r#412".into(), Some("https://github.com/o/r/pull/412".into())));
    assert_eq!(pr_link("https://github.com/o/r/pull/7/files").unwrap().0, "o/r#7");
    assert_eq!(pr_link("#9").unwrap(), ("#9".into(), None));
    assert!(pr_link("o/r/x#1").is_err());
    assert!(pr_link("https://github.com/o/r/issues/3").is_err());
}

async fn session(state: &AppState, id: &str, tab: &str, status: &str, since: i64) {
    sqlx::query(
        "INSERT INTO sessions (node, session_id, agent, tab, status, status_changed_at, running, pushed_at) \
         VALUES ('box', ?, 'claude', ?, ?, ?, 1, 0)",
    )
    .bind(id)
    .bind(tab)
    .bind(status)
    .bind(since)
    .execute(&state.db)
    .await
    .unwrap();
}

#[tokio::test]
async fn an_agent_sets_its_own_row_and_the_board_shows_it() {
    let state = AppState::for_tests().await;
    let now = now_ms();
    session(&state, "s1", "talira", "working", now - MINUTE).await;
    session(&state, "s2", "fleetlayer", "blocked", now - MINUTE).await;
    let me = SessionRef { node: "box".into(), tab: "talira".into(), session_id: None };
    let err = set(&state, &me, &BoardSet { progress: Some(40), ..Default::default() }).await.unwrap_err();
    assert!(err.to_string().contains("title"), "{err}");
    let req = BoardSet {
        title: Some("Redesigned   search filters".into()),
        progress: Some(72),
        story: Some("sc-8123".into()),
        pr: Some("o/r#412".into()),
        ..Default::default()
    };
    set(&state, &me, &req).await.unwrap();
    set(&state, &me, &BoardSet { progress: Some(80), ..Default::default() }).await.unwrap();
    let b = board(&state).await.unwrap();
    assert_eq!(b.rows.len(), 2);
    assert_eq!(b.rows[0].group, BoardGroup::Waiting, "waiting on him first");
    let r = &b.rows[1];
    assert_eq!(r.title.as_deref(), Some("Redesigned search filters"));
    assert_eq!(
        (r.progress, r.story.as_deref(), r.pr_url.as_deref()),
        (Some(80), Some("sc-8123"), Some("https://github.com/o/r/pull/412"))
    );
    assert!(set(&state, &me, &BoardSet { progress: Some(101), ..Default::default() }).await.is_err());
    // Made an ongoing role, the row drops the percentage it had; given both, the progress stays.
    set(&state, &me, &BoardSet { ongoing: Some(true), ..Default::default() }).await.unwrap();
    let r = board(&state).await.unwrap().rows.into_iter().find(|r| r.title.is_some()).unwrap();
    assert!(r.ongoing && r.progress.is_none(), "{:?}", (r.ongoing, r.progress));
    set(&state, &me, &BoardSet { ongoing: Some(false), progress: Some(80), ..Default::default() }).await.unwrap();

    // Another tab without a session the deck knows can't set a row.
    let stranger = SessionRef { node: "box".into(), tab: "nobody".into(), session_id: None };
    assert!(set(&state, &stranger, &BoardSet { title: Some("x".into()), ..Default::default() }).await.is_err());

    set(&state, &me, &BoardSet { clear: true, ..Default::default() }).await.unwrap();
    let b = board(&state).await.unwrap();
    assert!(b.rows.iter().all(|r| r.title.is_none()));
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM board_history").fetch_one(&state.db).await.unwrap();
    assert_eq!(n, 5, "every change kept, and the row as it was when cleared");
}

#[tokio::test]
async fn a_tab_on_the_skip_list_has_no_row_and_no_check_in() {
    let mut state = AppState::for_tests().await;
    let mut config = (*state.config).clone();
    config.status.checkins = true;
    config.status.skip_tabs = vec!["say-rig-*".into(), "fleetlayer stop e2e".into()];
    state.config = std::sync::Arc::new(config);
    let now = now_ms();
    session(&state, "s1", "talira", "blocked", now - 5 * MINUTE).await;
    session(&state, "s2", "say-rig-probe", "blocked", now - 5 * MINUTE).await;
    session(&state, "s3", "fleetlayer stop e2e", "working", now - 5 * MINUTE).await;
    let tabs: Vec<_> = board(&state).await.unwrap().rows.into_iter().filter_map(|r| r.tab).collect();
    assert_eq!(tabs, vec!["talira"], "the test rigs aren't on the board");
    tick(&state, now).await.unwrap();
    let (n,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM board_watch WHERE checkin_at IS NOT NULL AND session_id IN ('s2', 's3')")
            .fetch_one(&state.db)
            .await
            .unwrap();
    assert_eq!(n, 0, "and get no check-ins");
}

#[test]
fn skip_tabs_match_whole_names_or_a_prefix_with_a_star() {
    let cfg = crate::config::StatusConfig { skip_tabs: vec!["say-rig-*".into(), "e2e".into()], ..Default::default() };
    assert!(cfg.skips("say-rig-adfce6"));
    assert!(cfg.skips("e2e"));
    assert!(!cfg.skips("e2e-2"));
    assert!(!cfg.skips("say"));
}

#[tokio::test]
async fn a_stale_working_session_is_checked_in_with_once() {
    let mut state = AppState::for_tests().await;
    let mut config = (*state.config).clone();
    config.status.checkins = true;
    state.config = std::sync::Arc::new(config);
    let now = now_ms();
    session(&state, "s1", "talira", "working", now - 5 * MINUTE).await;
    session(&state, "s2", "old", "idle", now - 3 * 60 * MINUTE).await;
    // Both just seen: a session the board saw start gets a window before its first check-in.
    tick(&state, now - W).await.unwrap();
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM board_watch WHERE checkin_at IS NOT NULL")
        .fetch_one(&state.db)
        .await
        .unwrap();
    assert_eq!(n, 0, "nothing in a new session's first window");
    tick(&state, now).await.unwrap();
    let checkins: Vec<(String, Option<i64>)> =
        sqlx::query_as("SELECT session_id, checkin_at FROM board_watch ORDER BY session_id")
            .fetch_all(&state.db)
            .await
            .unwrap();
    assert_eq!(checkins, vec![("s1".into(), Some(now)), ("s2".into(), None)], "the idle one is left alone");
    // A minute later: not again.
    tick(&state, now + MINUTE).await.unwrap();
    let (at,): (Option<i64>,) = sqlx::query_as("SELECT checkin_at FROM board_watch WHERE session_id = 's1'")
        .fetch_one(&state.db)
        .await
        .unwrap();
    assert_eq!(at, Some(now));
}

#[tokio::test]
async fn a_second_entry_for_a_tab_on_the_board_gets_no_check_in() {
    let mut state = AppState::for_tests().await;
    let mut config = (*state.config).clone();
    config.status.checkins = true;
    state.config = std::sync::Arc::new(config);
    let now = now_ms();
    // A Codex thread with a row, and a placeholder for its pane under the same tab: the check-in would reach the
    // thread and tell it it has no row (14 Dec 2026).
    session(&state, "thread", "factgraph", "working", now - 5 * MINUTE).await;
    session(&state, "@w5:pBS", "factgraph", "working", now - 5 * MINUTE).await;
    session(&state, "other", "talira", "working", now - 5 * MINUTE).await;
    let me = SessionRef { node: "box".into(), tab: "factgraph".into(), session_id: Some("thread".into()) };
    set(&state, &me, &BoardSet { title: Some("Launch video".into()), progress: Some(60), ..Default::default() })
        .await
        .unwrap();
    tick(&state, now - W).await.unwrap();
    tick(&state, now + 2 * W).await.unwrap();
    let asked: Vec<(String,)> =
        sqlx::query_as("SELECT session_id FROM board_watch WHERE checkin_at IS NOT NULL ORDER BY session_id")
            .fetch_all(&state.db)
            .await
            .unwrap();
    assert_eq!(asked, vec![("other".into(),), ("thread".into(),)], "the placeholder isn't asked");
}

#[tokio::test]
async fn ongoing_and_cleared_rows_get_no_check_in() {
    let mut state = AppState::for_tests().await;
    let mut config = (*state.config).clone();
    config.status.checkins = true;
    state.config = std::sync::Arc::new(config);
    let now = now_ms();
    session(&state, "s1", "planning", "working", now - 5 * MINUTE).await;
    session(&state, "s2", "coord", "working", now - 5 * MINUTE).await;
    let planning = SessionRef { node: "box".into(), tab: "planning".into(), session_id: None };
    let coord = SessionRef { node: "box".into(), tab: "coord".into(), session_id: None };
    let role = BoardSet { title: Some("Planning".into()), ongoing: Some(true), ..Default::default() };
    set(&state, &planning, &role).await.unwrap();
    set(&state, &coord, &BoardSet { title: Some("x".into()), progress: Some(10), ..Default::default() }).await.unwrap();
    set(&state, &coord, &BoardSet { clear: true, ..Default::default() }).await.unwrap();
    // Hours later, both still working: neither is asked.
    tick(&state, now).await.unwrap();
    tick(&state, now + 3 * 60 * MINUTE).await.unwrap();
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM board_watch WHERE checkin_at IS NOT NULL")
        .fetch_one(&state.db)
        .await
        .unwrap();
    assert_eq!(n, 0);
}

#[test]
fn a_session_the_fleet_no_longer_lists_has_gone() {
    let fleet: crate::fleet_sessions::Fleet = serde_json::from_value(serde_json::json!({
        "nodes": [{"name": "agents", "online": true}],
        "sessions": [
            {"node": "agents", "sessionId": "live", "meta": {"tab": "talira", "status": "working"}},
            {"node": "agents", "sessionId": "ended", "meta": {"tab": "e2e"}, "ended": {"how": {"kind": "tab_closed"}, "at": "2026-11-30T03:00:00Z"}}
        ]
    }))
    .unwrap();
    let live = crate::fleet_sessions::Live::of(&fleet);
    assert!(live.keeps("agents", "live"));
    assert!(!live.keeps("agents", "ended"), "ended");
    assert!(!live.keeps("agents", "gone"), "not listed at all: its tab closed");
    assert!(live.keeps("laptop", "x"), "a machine without Fleetlayer: the deck's own table decides");
}

#[test]
fn the_check_in_says_what_the_row_says() {
    let now = 100 * MINUTE;
    let quote =
        |progress, ongoing| RowQuote { title: "LTV for signed PDFs", progress, ongoing, updated_at: now - 41 * MINUTE };
    let t = checkin_text(Some(quote(Some(40), false)), now);
    assert!(t.contains("\"LTV for signed PDFs\", 40%, updated 41 min ago"), "{t}");
    assert!(t.contains("quietdeck status --same"), "{t}");
    assert!(checkin_text(None, now).contains("you have no row yet"));
    // An ongoing role's row never quotes a percentage, even one kept from before it was ongoing.
    let t = checkin_text(Some(quote(Some(60), true)), now);
    assert!(t.contains("\"LTV for signed PDFs\" (an ongoing role), updated 41 min ago") && !t.contains("60%"), "{t}");
}
