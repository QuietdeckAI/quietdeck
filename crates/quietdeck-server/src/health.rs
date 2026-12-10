//! `/healthz/runners`: whether each runner is doing its job, for an uptime checker (Gatus). It fails (503) when a
//! runner isn't connected, hasn't read every mailbox lately, has left an approved action waiting, or can't hear its
//! rooms (Fleetlayer's event log unreadable for five minutes), and says which and since when, so the alert explains
//! itself. Times and node names only: no subjects, addresses or mail text.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use jiff::Timestamp;
use quietdeck_types::node::RunnerInfo;
use serde_json::{Value, json};

use crate::db::{Db, from_json, now_ms};
use crate::state::AppState;

/// A runner's last good mail check may be this old.
const MAIL_STALE_MS: i64 = 10 * 60_000;
/// After the deck starts, a runner may take this long to report its first mail check (one check interval, and its
/// reconnect): until then, having none isn't a problem. 30 Nov 2026: a deploy 18 s before Alertmanager's Watchdog
/// failed the alert-path heartbeat for half an hour though nothing was wrong.
const STARTUP_GRACE_MS: i64 = 15 * 60_000;
/// An approved action may wait this long for its runner.
const ACTION_STALE_MS: i64 = 15 * 60_000;
/// A runner's mail checks may report an error this long before it's a problem: a service it reads through restarting
/// on purpose (11 Dec 2026: Executor's nightly backup takes it down for about a minute, and both accounts' 503s failed
/// the alert-path heartbeat) clears at the next check, while a real outage still fails the next heartbeat.
const MAIL_ERROR_GRACE_MS: i64 = 5 * 60_000;
/// The runner's wake-ups may fail to reach its agent this long (an alert not handed over) before it's a problem.
const WAKE_STALE_MS: i64 = 15 * 60_000;

/// Keeps a node's health report, and since when its mail checks have been reporting an error.
pub fn record(state: &AppState, node: &str, health: quietdeck_types::node::RunnerHealth, at: Timestamp) {
    {
        let mut since = state.mail_failing_since.lock().expect("mail failing since");
        if health.mail_error.is_some() {
            since.entry(node.to_string()).or_insert(at);
        } else {
            since.remove(node);
        }
    }
    state.runner_health.lock().expect("runner health").insert(node.to_string(), (health, at));
}

/// The oldest release of an action still waiting for the runner of `agent` (node, tab), in epoch ms.
async fn oldest_waiting(db: &Db, node: &str, tab: &str) -> anyhow::Result<Option<i64>> {
    let row: (Option<i64>,) = sqlx::query_as(
        "SELECT MIN(d.released_at) FROM actions a \
         JOIN decisions d ON d.card_id = a.card_id AND d.card_version = a.card_version \
         JOIN cards c ON c.id = a.card_id AND c.version = a.card_version \
         WHERE a.status = 'released' AND d.released_at IS NOT NULL AND d.skipped IS NULL \
           AND d.handoff_reason IS NULL AND c.posted_node = ? AND c.posted_tab = ?",
    )
    .bind(node)
    .bind(tab)
    .fetch_one(db)
    .await?;
    Ok(row.0)
}

fn iso(ms: i64) -> String {
    Timestamp::from_millisecond(ms).map(|t| t.to_string()).unwrap_or_default()
}

/// Each runner's state and what's wrong with it, at `now` (epoch ms).
pub async fn report(state: &AppState, now: i64) -> anyhow::Result<(bool, Value)> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT name, runner_info FROM nodes WHERE runner_info IS NOT NULL AND revoked_at IS NULL ORDER BY name",
    )
    .fetch_all(&state.db)
    .await?;
    if rows.is_empty() {
        return Ok((false, json!({"ok": false, "problems": ["no node has its runner switched on"], "runners": []})));
    }
    let health = state.runner_health.lock().map(|h| h.clone()).unwrap_or_default();
    let failing_since = state.mail_failing_since.lock().map(|s| s.clone()).unwrap_or_default();
    let mut all_ok = true;
    let mut runners = vec![];
    for (name, info) in rows {
        let info: RunnerInfo = from_json(&info)?;
        let (agent_node, agent_tab) = info.agent(&name);
        let mut problems: Vec<String> = vec![];
        let connected = state.hub.is_connected(&name).await;
        if !connected {
            problems.push(format!("{name} isn't connected to the deck"));
        }
        let mail_ok_at = health.get(&name).and_then(|(h, _)| h.mail_ok_at).map(|t| t.as_millisecond());
        match mail_ok_at {
            Some(at) if now - at <= MAIL_STALE_MS => {}
            Some(at) => {
                problems.push(format!("no complete mail check since {} ({} min)", iso(at), (now - at) / 60_000))
            }
            None if now - crate::state::STARTED_AT.as_millisecond() < STARTUP_GRACE_MS => {}
            None => problems.push("no complete mail check reported since the deck started".into()),
        }
        // What went wrong in its last check: an account, the support inbox, the lease filters. Each clears on the
        // next check that works (28 Nov 2026: the lease filters failed for 11 minutes and nothing here said so).
        // A failure that has lasted past the grace, so a service restarting for a minute doesn't page anyone.
        if let Some(e) = health.get(&name).and_then(|(h, _)| h.mail_error.clone()) {
            let since = failing_since.get(&name).map_or(now, |t| t.as_millisecond());
            if now - since >= MAIL_ERROR_GRACE_MS {
                problems.push(format!("its last check failed: {e} (failing since {})", iso(since)));
            }
        }
        // Its wake-ups to the agent: new mail and alerts that aren't reaching it.
        if let Some((h, _)) = health.get(&name)
            && let Some(since) = h.wake_failing_since.map(|t| t.as_millisecond())
            && now - since > WAKE_STALE_MS
        {
            problems.push(format!(
                "its wake-ups haven't reached {agent_tab}@{agent_node} since {} ({} min): {}",
                iso(since),
                (now - since) / 60_000,
                h.wake_error.as_deref().unwrap_or("no error given")
            ));
        }
        // Its wake-ups follow the person's presence: a watch that keeps failing leaves it on its fixed quiet hours.
        if let Some(p) = crate::presence::problem(now) {
            problems.push(p);
        }
        // Its alerts rooms come through Fleetlayer's event log: one that can't be read leaves the agent deaf to them.
        if let Some(p) = crate::fleetlayer_events::problem(now) {
            problems.push(p);
        }
        // The oldest approved action waiting on any of its agents' cards.
        let mut waiting: Option<i64> = None;
        for (n, t) in info.agents(&name) {
            if let Some(at) = oldest_waiting(&state.db, &n, &t).await? {
                waiting = Some(waiting.map_or(at, |w| w.min(at)));
            }
        }
        if let Some(at) = waiting.filter(|at| now - at > ACTION_STALE_MS) {
            problems.push(format!("an approved action has waited since {} ({} min)", iso(at), (now - at) / 60_000));
        }
        all_ok &= problems.is_empty();
        runners.push(json!({
            "node": name,
            "agent": format!("{agent_tab}@{agent_node}"),
            "agents": info.agents(&name).iter().map(|(n, t)| format!("{t}@{n}")).collect::<Vec<_>>(),
            "connected": connected,
            "mail_ok_at": mail_ok_at.map(iso),
            "oldest_waiting_action_since": waiting.map(iso),
            "problems": problems,
        }));
    }
    Ok((all_ok, json!({"ok": all_ok, "runners": runners})))
}

pub async fn runners(State(state): State<AppState>) -> (StatusCode, Json<Value>) {
    match report(&state, now_ms()).await {
        Ok((true, body)) => (StatusCode::OK, Json(body)),
        Ok((false, body)) => (StatusCode::SERVICE_UNAVAILABLE, Json(body)),
        Err(e) => (StatusCode::SERVICE_UNAVAILABLE, Json(json!({"ok": false, "problems": [e.to_string()]}))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use quietdeck_types::node::RunnerHealth;

    #[tokio::test]
    async fn a_runner_that_stops_reading_mail_or_leaves_work_waiting_fails_and_says_why() {
        let state = AppState::for_tests().await;
        let (ok, body) = report(&state, now_ms()).await.unwrap();
        assert!(!ok && body["problems"][0].as_str().unwrap().contains("no node"), "{body}");

        sqlx::query("INSERT INTO nodes (name, token_hash, created_at) VALUES ('box-runner', 'h1', 0)")
            .execute(&state.db)
            .await
            .unwrap();
        let info =
            RunnerInfo { eligible: vec![], agent_tab: "triage@box".into(), accounts: vec![], agent_tabs: vec![] };
        crate::store::nodes::hello(&state.db, "box-runner", "test", Some(&info)).await.unwrap();
        let now = now_ms();
        let fresh = RunnerHealth { mail_ok_at: Timestamp::from_millisecond(now - 60_000).ok(), ..Default::default() };
        state.runner_health.lock().unwrap().insert("box-runner".into(), (fresh, Timestamp::now()));
        let (ok, body) = report(&state, now).await.unwrap();
        let problems = body["runners"][0]["problems"].as_array().unwrap().clone();
        assert!(!ok, "not connected in this test");
        assert_eq!(problems.len(), 1, "a fresh mail check is fine: {problems:?}");
        assert!(problems[0].as_str().unwrap().contains("isn't connected"));
        assert_eq!(body["runners"][0]["agent"], "triage@box");

        let stale =
            RunnerHealth { mail_ok_at: Timestamp::from_millisecond(now - 30 * 60_000).ok(), ..Default::default() };
        state.runner_health.lock().unwrap().insert("box-runner".into(), (stale, Timestamp::now()));
        let (_, body) = report(&state, now).await.unwrap();
        assert!(body["runners"][0]["problems"].to_string().contains("30 min"), "{body}");

        // A check that failed part-way (the lease filters here) is a problem too, though mail was read.
        let failing = RunnerHealth {
            mail_ok_at: Timestamp::from_millisecond(now - 60_000).ok(),
            mail_error: Some("Lease filters: no leases authority found".into()),
            ..Default::default()
        };
        // It's fine at first (a service restarting on purpose clears at the next check), a problem after 5 minutes,
        // and a check that works starts the clock again.
        let at = Timestamp::from_millisecond(now - 2 * 60_000).unwrap();
        record(&state, "box-runner", failing.clone(), at);
        let (_, body) = report(&state, now).await.unwrap();
        assert!(!body["runners"][0]["problems"].to_string().contains("Lease filters"), "{body}");
        record(&state, "box-runner", failing.clone(), Timestamp::now());
        let (_, body) = report(&state, now + 3 * 60_000).await.unwrap();
        assert!(body["runners"][0]["problems"].to_string().contains("Lease filters: no leases"), "{body}");
        record(&state, "box-runner", RunnerHealth { mail_error: None, ..failing.clone() }, Timestamp::now());
        record(&state, "box-runner", failing, Timestamp::now());
        let (_, body) = report(&state, now + 3 * 60_000).await.unwrap();
        assert!(!body["runners"][0]["problems"].to_string().contains("Lease filters"), "{body}");

        // Wake-ups that don't reach the agent: fine for a while (it retries), a problem after 15 minutes.
        let undelivered = |mins: i64| RunnerHealth {
            mail_ok_at: Timestamp::from_millisecond(now - 60_000).ok(),
            wake_failing_since: Timestamp::from_millisecond(now - mins * 60_000).ok(),
            wake_error: Some("the session isn't running".into()),
            ..Default::default()
        };
        state.runner_health.lock().unwrap().insert("box-runner".into(), (undelivered(5), Timestamp::now()));
        let (_, body) = report(&state, now).await.unwrap();
        assert!(!body["runners"][0]["problems"].to_string().contains("wake-ups"), "{body}");
        state.runner_health.lock().unwrap().insert("box-runner".into(), (undelivered(20), Timestamp::now()));
        let (_, body) = report(&state, now).await.unwrap();
        let problems = body["runners"][0]["problems"].to_string();
        assert!(problems.contains("wake-ups haven't reached") && problems.contains("isn't running"), "{body}");

        // Just after the deck starts, a runner that hasn't reported a check yet is fine; a while later it isn't.
        state.runner_health.lock().unwrap().clear();
        let started = crate::state::STARTED_AT.as_millisecond();
        let (_, body) = report(&state, started + 60_000).await.unwrap();
        assert!(!body["runners"][0]["problems"].to_string().contains("mail check"), "{body}");
        let (_, body) = report(&state, started + 20 * 60_000).await.unwrap();
        assert!(body["runners"][0]["problems"].to_string().contains("no complete mail check reported"), "{body}");

        // An approved action the runner hasn't run: fine at first, a problem after 15 minutes.
        let me = quietdeck_types::SessionRef { node: "box".into(), tab: "triage".into(), session_id: None };
        let input: quietdeck_types::card::CardInput = serde_json::from_value(json!({"account": "personal",
            "thread_key": "t1", "subject": "s", "summary": "s", "section": "actions", "reason": "r",
            "actions": [{"type": "archive", "account": "personal", "thread_id": "t1"}]}))
        .unwrap();
        let card = crate::store::cards::add(&state.db, &me, &input, quietdeck_types::card::CardState::Open, None)
            .await
            .unwrap()
            .card;
        let d = quietdeck_types::decision::CardDecision {
            card_id: card.id,
            version: card.version,
            kind: quietdeck_types::card::DecisionKind::Approve,
            fields: None,
            text: None,
        };
        let req =
            quietdeck_types::decision::ApproveAll { cards: vec![d], timeline: vec![], single: None, on_screen: None };
        crate::store::decisions::approve_all(&state.db, &req, 0).await.unwrap();
        crate::store::decisions::release_due(&state.db).await.unwrap();
        let (_, body) = report(&state, now_ms()).await.unwrap();
        assert!(!body["runners"][0]["problems"].to_string().contains("approved action"), "{body}");
        let (_, body) = report(&state, now_ms() + 20 * 60_000).await.unwrap();
        assert!(body["runners"][0]["problems"].to_string().contains("approved action has waited"), "{body}");
    }
}
