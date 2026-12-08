use super::*;
use quietdeck_types::report::ReportSet;

/// A Work document written by `overseer@agents`.
async fn work_doc(state: &AppState) -> Document {
    doc_of(state, "Work", DocumentKind::Work, ("agents", "overseer")).await
}

/// A document of this kind, named `name`, written by the session `(node, tab)`.
pub(super) async fn doc_of(state: &AppState, name: &str, kind: DocumentKind, (node, tab): (&str, &str)) -> Document {
    let add = quietdeck_types::document::DocumentAdd {
        slug: name.to_lowercase().replace(' ', "-"),
        name: name.into(),
        tab: name.into(),
        kind,
        writer_node: Some(node.into()),
        writer_tab: Some(tab.into()),
        position: None,
    };
    crate::documents::add(state, add).await.unwrap()
}

/// Approve All on this version of the report, as the page on screen asks.
pub(super) async fn approve_report_now(state: &AppState, r: &Report) -> quietdeck_types::decision::Approving {
    let req = quietdeck_types::decision::ApproveReport {
        report_id: r.id,
        report_version: r.version,
        timeline: vec![],
        on_screen: None,
    };
    crate::ops::approve_report(state, req).await.unwrap()
}

pub(super) fn me() -> SessionRef {
    SessionRef { node: "n1".into(), tab: "email triage".into(), session_id: Some("s1".into()) }
}

#[tokio::test]
async fn a_chat_reply_shows_with_the_reports_changes_as_a_reply() {
    let state = AppState::for_tests().await;
    assert!(chat_reply(&state, &inbox(&state.db).await.unwrap(), "Done").await.is_err(), "no report to show it on");
    let set = ReportSet { markdown: "# Inbox".into(), base: None, new: true, change: None, allow_shrink: false };
    super::set(&state, &me(), &inbox(&state.db).await.unwrap(), set).await.unwrap();
    assert!(chat_reply(&state, &inbox(&state.db).await.unwrap(), "  ").await.is_err());
    chat_reply(&state, &inbox(&state.db).await.unwrap(), "I'll keep the Acme thread in your inbox until Friday.")
        .await
        .unwrap();
    let r = current(&state.db, INBOX_ID).await.unwrap().unwrap();
    let last = r.changes.last().unwrap();
    assert!(last.reply && last.cards.is_empty());
    assert_eq!(last.summary, "I'll keep the Acme thread in your inbox until Friday.");
}

#[tokio::test]
async fn a_report_is_edited_from_the_version_the_agent_saw() {
    let state = AppState::for_tests().await;
    let set = |markdown: &str, base: Option<i64>, new: bool| ReportSet {
        markdown: markdown.into(),
        base,
        new,
        change: None,
        allow_shrink: false,
    };
    let r = super::set(&state, &me(), &inbox(&state.db).await.unwrap(), set("# Round", None, false)).await.unwrap();
    assert_eq!((r.version, r.markdown.as_str()), (1, "# Round"));
    let r = super::set(&state, &me(), &inbox(&state.db).await.unwrap(), set("# Round\n- more", Some(1), false))
        .await
        .unwrap();
    assert_eq!(r.version, 2);
    let stale =
        super::set(&state, &me(), &inbox(&state.db).await.unwrap(), set("# Old", Some(1), false)).await.unwrap_err();
    assert!(stale.to_string().contains("version 2"), "{stale}");
    let missing = super::set(
        &state,
        &me(),
        &inbox(&state.db).await.unwrap(),
        set("<Default cards=\"c_99\">archive</Default>", Some(2), false),
    )
    .await
    .unwrap_err();
    assert!(missing.to_string().contains("no card c_99"), "{missing}");
    let fresh =
        super::set(&state, &me(), &inbox(&state.db).await.unwrap(), set("# Next round", None, true)).await.unwrap();
    assert_ne!(fresh.id, r.id);
    assert_eq!(fresh.version, 1);
}

#[tokio::test]
async fn approve_report_takes_the_cards_of_every_default_he_didnt_change() {
    let state = AppState::for_tests().await;
    let card = |thread: &str| -> quietdeck_types::card::CardInput {
        serde_json::from_value(serde_json::json!({"account": "personal", "thread_key": thread, "subject": "s",
            "summary": "x", "section": "actions", "reason": "r",
            "actions": [{"type": "archive", "account": "personal", "thread_id": thread}]}))
        .unwrap()
    };
    let mut ids = vec![];
    for t in ["t1", "t2", "t3"] {
        let added = crate::store::cards::add(&state.db, &me(), &card(t), quietdeck_types::card::CardState::Open, None)
            .await
            .unwrap();
        ids.push(added.card.id);
    }
    let md = format!(
        "1. One\n   <Default cards=\"c_{a} c_{b}\">Archive both</Default>\n2. Two\n   <Default cards=\"c_{c}\">Archive</Default>\n",
        a = ids[0],
        b = ids[1],
        c = ids[2]
    );
    let r = super::set(
        &state,
        &me(),
        &inbox(&state.db).await.unwrap(),
        ReportSet { markdown: md, base: None, new: true, change: None, allow_shrink: false },
    )
    .await
    .unwrap();
    // He changed the second default: its card waits for the agent.
    let r = answer(
        &state,
        quietdeck_types::report::ReportAnswerAdd {
            report_id: r.id,
            report_version: r.version,
            control: format!("cards:c_{}", ids[2]),
            kind: AnswerKind::Change,
            about: "Archive".into(),
            value: "forward it to api instead".into(),
            cards: None,
        },
    )
    .await
    .unwrap();
    let req = |version| quietdeck_types::decision::ApproveReport {
        report_id: r.id,
        report_version: version,
        timeline: vec![],
        on_screen: None,
    };
    let stale = crate::ops::approve_report(&state, req(r.version - 1)).await;
    assert!(matches!(stale, Err(AppError::Conflict(_))), "an older version on screen is refused");
    let a = crate::ops::approve_report(&state, req(r.version)).await.unwrap();
    let mut took = a.cards.clone();
    took.sort_unstable();
    assert_eq!(took, vec![ids[0], ids[1]], "the changed default's card isn't approved");
}

#[tokio::test]
async fn approve_all_passes_question_panels_by_and_the_agent_replies_in_their_thread() {
    let state = AppState::for_tests().await;
    let input: quietdeck_types::card::CardInput = serde_json::from_value(serde_json::json!({"account": "personal",
        "thread_key": "t1", "subject": "s", "summary": "x", "section": "actions", "reason": "r",
        "actions": [{"type": "archive", "account": "personal", "thread_id": "t1"}]}))
    .unwrap();
    let card = crate::store::cards::add(&state.db, &me(), &input, quietdeck_types::card::CardState::Open, None)
        .await
        .unwrap()
        .card;
    let md = format!(
        "1. One\n   <Default cards=\"c_{id}\">Archive</Default>\n2. Venue\n   \
         <Ask id=\"budget\">How much can I spend?</Ask>\n\n<Ask id=\"me\" options=\"Yes|No\">Was this you?</Ask>\n",
        id = card.id
    );
    let r = super::set(
        &state,
        &me(),
        &inbox(&state.db).await.unwrap(),
        ReportSet { markdown: md, base: None, new: true, change: None, allow_shrink: false },
    )
    .await
    .unwrap();
    answer(
        &state,
        quietdeck_types::report::ReportAnswerAdd {
            report_id: r.id,
            report_version: r.version,
            control: "budget".into(),
            kind: AnswerKind::Choice,
            about: "How much can I spend?".into(),
            value: "Up to $2k".into(),
            cards: None,
        },
    )
    .await
    .unwrap();
    let r = reply(
        &state,
        &inbox(&state.db).await.unwrap(),
        ReportReply { to: "budget".into(), text: "Booked at $1.8k".into() },
    )
    .await
    .unwrap();
    let thread: Vec<_> = r.answers.iter().filter(|a| a.control == "budget").map(|a| a.kind).collect();
    assert_eq!(thread, vec![AnswerKind::Choice, AnswerKind::Reply]);
    let bad = reply(&state, &inbox(&state.db).await.unwrap(), ReportReply { to: "nope".into(), text: "x".into() })
        .await
        .unwrap_err();
    assert!(bad.to_string().contains("question"), "{bad}");
    // He'd rather talk "Was this you?" over than pick: a message in its chat, which doesn't hold up Approve All.
    answer(
        &state,
        quietdeck_types::report::ReportAnswerAdd {
            report_id: r.id,
            report_version: r.version,
            control: "me".into(),
            kind: AnswerKind::Change,
            about: "Was this you?".into(),
            value: "Which device was it?".into(),
            cards: None,
        },
    )
    .await
    .unwrap();
    let r = reply(&state, &inbox(&state.db).await.unwrap(), ReportReply { to: "me".into(), text: "An iPad".into() })
        .await
        .unwrap();
    let thread: Vec<_> = r.answers.iter().filter(|a| a.control == "me").map(|a| a.kind).collect();
    assert_eq!(thread, vec![AnswerKind::Change, AnswerKind::Reply]);
    let req = quietdeck_types::decision::ApproveReport {
        report_id: r.id,
        report_version: r.version,
        timeline: vec![],
        on_screen: None,
    };
    let a = crate::ops::approve_report(&state, req).await.unwrap();
    assert_eq!(a.cards, vec![card.id], "the default's card, and nothing for either question");
}

#[tokio::test]
async fn the_inbox_is_done_while_a_card_on_work_still_waits() {
    let state = AppState::for_tests().await;
    let overseer = SessionRef { node: "agents".into(), tab: "overseer".into(), session_id: None };
    let work = work_doc(&state).await;
    let close: quietdeck_types::card::CardInput = serde_json::from_value(serde_json::json!({
        "account": "sessions", "thread_key": "t9", "subject": "s", "summary": "x", "section": "actions",
        "reason": "r", "actions": [{"type": "session", "op": "close", "to": {"node": "mac", "tab": "research"}}]}))
    .unwrap();
    let open = quietdeck_types::card::CardState::Open;
    crate::store::cards::add(&state.db, &overseer, &close, open, None).await.unwrap();
    let inbox_doc = inbox(&state.db).await.unwrap();
    let new = |md: &str| quietdeck_types::report::ReportSet {
        markdown: md.into(),
        base: None,
        new: true,
        change: None,
        allow_shrink: false,
    };
    super::set(&state, &me(), &inbox_doc, new("# Inbox\n")).await.unwrap();
    super::done(&state, &inbox_doc).await.expect("the overseer's card is Work's, not the Inbox's");
    super::set(&state, &overseer, &work, new("# Work\n")).await.unwrap();
    let err = super::done(&state, &work).await.unwrap_err().to_string();
    assert!(err.contains("cards still wait"), "{err}");
}

/// Retyping a Work answer is deprecated (sc-11232): still routed and marked so in the spec, it answers 409 with why.
#[tokio::test]
async fn the_deprecated_retype_route_answers_conflict() {
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    let state = crate::state::AppState::for_tests().await;
    let code = crate::store::nodes::create_enrolment_code(&state.db).await.unwrap();
    let node = crate::store::nodes::enrol(&state.db, &code.code, "laptop").await.unwrap();
    let (router, spec) = crate::openapi::routes(state.clone());
    let app = router.with_state(state);
    assert_eq!(spec["paths"]["/api/v1/report/answers/retype"]["post"]["deprecated"], serde_json::json!(true));
    assert!(spec["paths"]["/api/v1/report/answers"]["post"].get("deprecated").is_none());
    let post = |token: Option<&str>| {
        let mut req =
            axum::http::Request::post("/api/v1/report/answers/retype").header("content-type", "application/json");
        if let Some(t) = token {
            req = req.header("authorization", format!("Bearer {t}"));
        }
        req.body(axum::body::Body::from(r#"{"answer_id": 7}"#)).unwrap()
    };
    assert_eq!(app.clone().oneshot(post(None)).await.unwrap().status(), 401, "still signed in first");
    let res = app.oneshot(post(Some(&node.token))).await.unwrap();
    assert_eq!(res.status(), 409);
    let body: serde_json::Value = serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body["error"], crate::api::RETYPE_GONE, "{body}");
}

#[tokio::test]
async fn a_work_document_sits_beside_the_inbox_and_approve_all_leaves_its_fyi() {
    let state = AppState::for_tests().await;
    let overseer = SessionRef { node: "agents".into(), tab: "overseer".into(), session_id: None };
    let work = work_doc(&state).await;
    let input = |thread: &str| -> quietdeck_types::card::CardInput {
        serde_json::from_value(serde_json::json!({"account": "personal", "thread_key": thread, "subject": "s",
            "summary": "x", "section": "actions", "reason": "r",
            "actions": [{"type": "archive", "account": "personal", "thread_id": thread}]}))
        .unwrap()
    };
    let open = quietdeck_types::card::CardState::Open;
    let mail = crate::store::cards::add(&state.db, &me(), &input("t1"), open, None).await.unwrap().card;
    let inbox_doc = inbox(&state.db).await.unwrap();
    super::set(
        &state,
        &me(),
        &inbox_doc,
        ReportSet { markdown: "# Inbox".into(), base: None, new: true, change: None, allow_shrink: false },
    )
    .await
    .unwrap();
    // The triage agent can't write Work; its writer can.
    assert!(
        super::set(
            &state,
            &me(),
            &work,
            ReportSet { markdown: "# x".into(), base: None, new: false, change: None, allow_shrink: false }
        )
        .await
        .is_err()
    );
    // Work is status only: entries with their session lines, and an FYI part.
    let md = "# Needs you\n\n1. **`enterprise` finished.** <Question id=\"q_3\"/>\n   \
              <Session name=\"enterprise@mac\"/>\n\n## FYI\n\n- `ci` finished: green.\n- `docs` shipped.\n";
    let w = super::set(
        &state,
        &overseer,
        &work,
        ReportSet { markdown: md.into(), base: None, new: false, change: None, allow_shrink: false },
    )
    .await
    .unwrap();
    assert_eq!(w.document_id, work.id);
    assert!(w.cards_not_in_report.is_empty());
    // Each document lists only its own unnamed cards.
    let i = current(&state.db, INBOX_ID).await.unwrap().unwrap();
    assert_eq!(i.cards_not_in_report, vec![mail.id]);
    assert_eq!(i.markdown, "# Inbox");
    // A Work document is never replaced.
    let again = ReportSet { markdown: "# new".into(), base: None, new: true, change: None, allow_shrink: false };
    assert!(super::set(&state, &overseer, &work, again).await.is_err());
    // Approve All on Work has nothing to approve, keeps no History, and leaves the FYI list to its own Archive all.
    assert!(approve_report_now(&state, &w).await.cards.is_empty());
    let w = current(&state.db, work.id).await.unwrap().unwrap();
    assert!(w.markdown.contains("`ci` finished"), "{}", w.markdown);
    assert!(snapshots_between(&state.db, 0, i64::MAX).await.unwrap().is_empty(), "History keeps the Inbox only");
    let cleared = super::fyi_clear(&state, &work).await.unwrap().unwrap();
    assert!(!cleared.markdown.contains("## FYI") && cleared.markdown.contains("<Session name="));
}

#[tokio::test]
async fn each_item_keeps_the_time_its_text_last_changed() {
    let state = AppState::for_tests().await;
    let write = |md: &'static str, now: i64| {
        let db = state.db.clone();
        async move {
            let mut tx = crate::db::write_tx(&db).await.unwrap();
            track_items(&mut tx, 7, md, now).await.unwrap();
            tx.commit().await.unwrap();
        }
    };
    write("# Needs you\n\n1. a\n2. b\n", 1_000).await;
    write("# Needs you\n\n1. a\n2. b, reworded\n3. c\n", 5_000).await;
    let times =
        item_times(&state.db, 7, "# Needs you\n\n1. a\n2. b, reworded\n3. c\n- unknown\n", 9_000).await.unwrap();
    let ms: Vec<i64> = times.iter().map(|t| t.as_millisecond()).collect();
    assert_eq!(ms, vec![1_000, 5_000, 5_000, 9_000]);
    let (left,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM report_items WHERE document_id = 7").fetch_one(&state.db).await.unwrap();
    assert_eq!(left, 3, "the old wording of b is forgotten");
}

#[tokio::test]
async fn the_report_lists_open_cards_no_default_names() {
    let state = AppState::for_tests().await;
    let card = |thread: &str| -> quietdeck_types::card::CardInput {
        serde_json::from_value(serde_json::json!({"account": "personal", "thread_key": thread, "subject": "s",
            "summary": "x", "section": "archive_list", "reason": "r",
            "actions": [{"type": "archive", "account": "personal", "thread_id": thread}]}))
        .unwrap()
    };
    let mut ids = vec![];
    for t in ["t1", "t2", "t3"] {
        let added = crate::store::cards::add(&state.db, &me(), &card(t), quietdeck_types::card::CardState::Open, None)
            .await
            .unwrap();
        ids.push(added.card.id);
    }
    let md = format!("<Default cards=\"c_{}\">archive</Default>", ids[0]);
    let r = super::set(
        &state,
        &me(),
        &inbox(&state.db).await.unwrap(),
        ReportSet { markdown: md, base: None, new: false, change: None, allow_shrink: false },
    )
    .await
    .unwrap();
    assert_eq!(r.cards_not_in_report, vec![ids[1], ids[2]]);
    let md = format!("<Default cards=\"c_{} c_{} c_{}\">archive</Default>", ids[0], ids[1], ids[2]);
    let r = super::set(
        &state,
        &me(),
        &inbox(&state.db).await.unwrap(),
        ReportSet { markdown: md, base: Some(1), new: false, change: None, allow_shrink: false },
    )
    .await
    .unwrap();
    assert!(r.cards_not_in_report.is_empty());

    let mut forward = card("t4");
    forward.actions.insert(
        0,
        serde_json::from_value(serde_json::json!({"type": "forward", "to": {"node": "n", "tab": "ci"},
            "text": "see thread t4"}))
        .unwrap(),
    );
    let fwd = crate::store::cards::add(&state.db, &me(), &forward, quietdeck_types::card::CardState::Open, None)
        .await
        .unwrap()
        .card
        .id;
    let md = format!("<Default id=\"archive-all\" cards=\"c_{} c_{fwd}\">Archive all</Default>", ids[0]);
    let refused = super::set(
        &state,
        &me(),
        &inbox(&state.db).await.unwrap(),
        ReportSet { markdown: md, base: Some(2), new: false, change: None, allow_shrink: false },
    )
    .await
    .unwrap_err();
    assert!(refused.to_string().contains(&format!("c_{fwd} has forward")), "{refused}");
    // Closing an Intercom conversation is Intercom's archive: Archive all takes it (Nathan, 3 Dec 2026).
    let mut pitch = card("t6");
    pitch.actions.insert(
        0,
        serde_json::from_value(serde_json::json!({"type": "close_conversation", "account": "intercom",
            "conversation_id": "123"}))
        .unwrap(),
    );
    let close = crate::store::cards::add(&state.db, &me(), &pitch, quietdeck_types::card::CardState::Open, None)
        .await
        .unwrap()
        .card
        .id;
    assert!(
        archive_all_problems(
            &state.db,
            &format!("<Default id=\"archive-all\" cards=\"c_{close}\">Archive all</Default>")
        )
        .await
        .unwrap()
        .is_empty()
    );
    let md = format!(
        "<Default cards=\"c_{fwd}\">Forward to `ci`, then archive</Default>\n\
         <Default id=\"archive-all\" cards=\"c_{} c_{} c_{}\">Archive all</Default>",
        ids[0], ids[1], ids[2]
    );
    super::set(
        &state,
        &me(),
        &inbox(&state.db).await.unwrap(),
        ReportSet { markdown: md, base: Some(2), new: false, change: None, allow_shrink: false },
    )
    .await
    .unwrap();

    // Two forwards to different tabs under one Default: one Default per action.
    let mut other = card("t5");
    other.actions.insert(
        0,
        serde_json::from_value(serde_json::json!({"type": "forward", "to": {"node": "n", "tab": "talira infra"},
            "text": "see thread t5"}))
        .unwrap(),
    );
    let fwd2 = crate::store::cards::add(&state.db, &me(), &other, quietdeck_types::card::CardState::Open, None)
        .await
        .unwrap()
        .card
        .id;
    let md = format!("- Two alerts.\n  <Default cards=\"c_{fwd} c_{fwd2}\">Forward and archive</Default>");
    let refused = super::set(
        &state,
        &me(),
        &inbox(&state.db).await.unwrap(),
        ReportSet { markdown: md, base: Some(3), new: false, change: None, allow_shrink: false },
    )
    .await
    .unwrap_err();
    assert!(refused.to_string().contains("do different things"), "{refused}");
    assert!(refused.to_string().contains("forward to talira infra@n"), "{refused}");
}

#[tokio::test]
async fn a_message_that_didnt_reach_the_agent_is_retried_until_it_does() {
    let state = AppState::for_tests().await;
    let set = ReportSet { markdown: "# Inbox".into(), base: None, new: true, change: None, allow_shrink: false };
    let r = super::set(&state, &me(), &inbox(&state.db).await.unwrap(), set).await.unwrap();
    let now = now_ms();
    for (at, picked) in [(now - 5 * 60_000, None), (now - 10_000, None), (now - 5 * 60_000, Some(now))] {
        sqlx::query(
            "INSERT INTO report_answers (report_id, report_version, control, kind, about, value, answered_at, \
             picked_up_at) VALUES (?, 1, 'x', 'change', 'x', 'Do it', ?, ?)",
        )
        .bind(r.id)
        .bind(at)
        .bind(picked)
        .execute(&state.db)
        .await
        .unwrap();
    }
    // The agent can't be reached (no such session here): nothing is marked, so the next minute tries again.
    assert_eq!(nudge_waiting_answers(&state, now).await.unwrap(), 0);
    let (marked,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM report_answers WHERE nudged_at IS NOT NULL")
        .fetch_one(&state.db)
        .await
        .unwrap();
    assert_eq!(marked, 0);
}

#[tokio::test]
async fn the_report_holds_still_while_its_approve_all_is_carried_out() {
    let state = AppState::for_tests().await;
    let input: quietdeck_types::card::CardInput = serde_json::from_value(serde_json::json!({
        "account": "personal", "thread_key": "t1", "subject": "s", "summary": "x", "section": "archive_list",
        "reason": "r", "actions": [{"type": "archive", "account": "personal", "thread_id": "t1"}]}))
    .unwrap();
    let c = crate::store::cards::add(&state.db, &me(), &input, quietdeck_types::card::CardState::Open, None)
        .await
        .unwrap()
        .card;
    let set = |markdown: String, base: Option<i64>| ReportSet {
        markdown,
        base,
        new: false,
        change: None,
        allow_shrink: false,
    };
    let r = super::set(
        &state,
        &me(),
        &inbox(&state.db).await.unwrap(),
        set(format!("<Default cards=\"c_{}\">Archive</Default>", c.id), None),
    )
    .await
    .unwrap();
    let req = quietdeck_types::decision::ApproveReport {
        report_id: r.id,
        report_version: r.version,
        timeline: vec![],
        on_screen: None,
    };
    let a = crate::ops::approve_report(&state, req).await.unwrap();
    assert_eq!(a.cards, vec![c.id]);
    let refused =
        super::set(&state, &me(), &inbox(&state.db).await.unwrap(), set("# New mail".into(), Some(r.version)))
            .await
            .unwrap_err();
    assert!(matches!(refused, AppError::Conflict(_)), "{refused}");
    assert!(refused.to_string().contains("Approve All"), "{refused}");
    crate::ops::undo(&state, &a.batch).await.unwrap();
    super::set(&state, &me(), &inbox(&state.db).await.unwrap(), set("# New mail".into(), Some(r.version)))
        .await
        .unwrap();
}

#[tokio::test]
async fn approve_all_keeps_a_snapshot_and_one_defaults_approve_does_not() {
    let state = AppState::for_tests().await;
    let input: quietdeck_types::card::CardInput = serde_json::from_value(serde_json::json!({
        "account": "personal", "thread_key": "t1", "subject": "s", "summary": "x", "section": "archive_list",
        "reason": "r", "actions": [{"type": "archive", "account": "personal", "thread_id": "t1"}]}))
    .unwrap();
    let mut ids = vec![];
    for t in ["t1", "t2"] {
        let mut i = input.clone();
        i.thread_key = t.into();
        let c = crate::store::cards::add(&state.db, &me(), &i, quietdeck_types::card::CardState::Open, None)
            .await
            .unwrap()
            .card;
        ids.push((c.id, c.version));
    }
    let md = format!("<Default id=\"archive-all\" cards=\"c_{} c_{}\">Archive all</Default>", ids[0].0, ids[1].0);
    super::set(
        &state,
        &me(),
        &inbox(&state.db).await.unwrap(),
        ReportSet { markdown: md, base: None, new: false, change: None, allow_shrink: false },
    )
    .await
    .unwrap();
    let decision = |(id, version): (i64, i64)| quietdeck_types::decision::CardDecision {
        card_id: id,
        version,
        kind: quietdeck_types::card::DecisionKind::Approve,
        fields: None,
        text: None,
    };
    let all = |single| quietdeck_types::decision::ApproveAll {
        cards: vec![decision(ids[0])],
        timeline: vec![],
        single,
        on_screen: None,
    };
    crate::ops::approve_all(&state, all(Some(true))).await.unwrap();
    let count = || async { snapshots_between(&state.db, 0, i64::MAX).await.unwrap().len() };
    assert_eq!(count().await, 0, "one default's Approve keeps no snapshot");
    let mut whole = all(None);
    whole.cards = vec![decision(ids[1])];
    crate::ops::approve_all(&state, whole).await.unwrap();
    assert_eq!(count().await, 1, "Approve All does");
}

#[tokio::test]
async fn answers_are_kept_and_taken_once_when_the_agent_was_away() {
    let state = AppState::for_tests().await;
    let r = super::set(
        &state,
        &me(),
        &inbox(&state.db).await.unwrap(),
        ReportSet { markdown: "x".into(), base: None, new: false, change: None, allow_shrink: false },
    )
    .await
    .unwrap();
    let r = answer(
        &state,
        ReportAnswerAdd {
            report_id: r.id,
            report_version: r.version,
            control: "signin".into(),
            kind: AnswerKind::Choice,
            about: "Was this you?".into(),
            value: "No".into(),
            cards: None,
        },
    )
    .await
    .unwrap();
    // No node is connected in tests, so the answer waits.
    assert_eq!(r.answers.len(), 1);
    assert!(!r.answers[0].picked_up);
    let taken = take_answers(&state, &inbox(&state.db).await.unwrap()).await.unwrap();
    assert_eq!(taken.len(), 1);
    assert_eq!(taken[0].value, "No");
    assert!(take_answers(&state, &inbox(&state.db).await.unwrap()).await.unwrap().is_empty());
    // "signin" isn't in the report any more (it never was here), but he answered it, so its thread takes a reply.
    let r = reply(
        &state,
        &inbox(&state.db).await.unwrap(),
        ReportReply { to: "signin".into(), text: "Signed it out".into() },
    )
    .await
    .unwrap();
    assert_eq!(r.answers.last().map(|a| a.control.as_str()), Some("signin"));
    let chat = chat(
        &state,
        &inbox(&state.db).await.unwrap(),
        ReportChat { text: "archive the HelloFresh ones from now on".into() },
    )
    .await;
    assert!(chat.is_err(), "nobody is running, so the chat fails at once");
}

#[tokio::test]
async fn an_answer_about_cards_joins_their_thread_and_reaches_the_decision() {
    let state = AppState::for_tests().await;
    let markdown = "<Ask id=\"invoice\" options=\"DocSpring, Inc.|Me\" cards=\"c_5\">Who should BizSpace \
                    invoice?</Ask>";
    let r = super::set(
        &state,
        &me(),
        &inbox(&state.db).await.unwrap(),
        ReportSet { markdown: markdown.into(), base: None, new: false, change: None, allow_shrink: false },
    )
    .await
    .unwrap();
    let pick = |cards: Option<&str>| ReportAnswerAdd {
        report_id: r.id,
        report_version: r.version,
        control: "invoice".into(),
        kind: AnswerKind::Choice,
        about: "Who should BizSpace invoice?".into(),
        value: "DocSpring, Inc.".into(),
        cards: cards.map(str::to_string),
    };
    let r = answer(&state, pick(Some(" c_5 "))).await.unwrap();
    assert_eq!(r.answers[0].cards.as_deref(), Some("c_5"));
    assert_eq!(changes_for_card(&state.db, 5).await.unwrap(), vec!["Who should BizSpace invoice? DocSpring, Inc."]);
    assert!(changes_for_card(&state.db, 6).await.unwrap().is_empty());

    // Without cards, or with a value that names none, the answer stays on its question.
    let r = answer(&state, pick(Some("soon"))).await.unwrap();
    assert_eq!(r.answers[1].cards, None);
    answer(&state, pick(None)).await.unwrap();
    assert_eq!(changes_for_card(&state.db, 5).await.unwrap().len(), 1);
}

#[tokio::test]
async fn approve_all_keeps_the_document_with_this_rounds_answers_and_undo_drops_it() {
    let state = AppState::for_tests().await;
    let r = super::set(
        &state,
        &me(),
        &inbox(&state.db).await.unwrap(),
        ReportSet { markdown: "# Round".into(), base: None, new: false, change: None, allow_shrink: false },
    )
    .await
    .unwrap();
    let change = |value: &str| ReportAnswerAdd {
        report_id: r.id,
        report_version: r.version,
        control: "archive-all".into(),
        kind: AnswerKind::Change,
        about: "Archive all".into(),
        value: value.into(),
        cards: None,
    };
    answer(&state, change("keep the Stripe one")).await.unwrap();
    snapshot(&state.db, INBOX_ID, "b1", &[7]).await.unwrap();
    let listed = snapshots_between(&state.db, 0, i64::MAX).await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!((listed[0].approved, listed[0].answers), (1, 1));
    let first = snapshot_get(&state.db, listed[0].id).await.unwrap();
    assert_eq!(first.report.markdown, "# Round");
    assert_eq!(first.round_answers[0].value, "keep the Stripe one");

    // The next Approve All lists only what was said after the first one.
    answer(&state, change("and the Amex one")).await.unwrap();
    snapshot(&state.db, INBOX_ID, "b2", &[8, 9]).await.unwrap();
    let listed = snapshots_between(&state.db, 0, i64::MAX).await.unwrap();
    let second = snapshot_get(&state.db, listed.iter().find(|s| s.approved == 2).unwrap().id).await.unwrap();
    let values: Vec<&str> = second.round_answers.iter().map(|a| a.value.as_str()).collect();
    assert_eq!(values, ["and the Amex one"]);
    assert_eq!(second.report.answers.len(), 2, "the report itself keeps every answer");

    drop_snapshot(&state.db, "b2").await.unwrap();
    assert_eq!(snapshots_between(&state.db, 0, i64::MAX).await.unwrap().len(), 1);
}
