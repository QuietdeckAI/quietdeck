//! The overseer watch: the deck wakes the agent that writes a Work document when one of the person's sessions needs a
//! look. A session that went idle (and stayed idle two minutes) or is blocked on a prompt is named once per change (a
//! new status time, and for an idle session, work since it was last named: done to idle isn't new work), a
//! few at a time in one message, and a session is named at most once every five minutes. A session that went idle more
//! than six hours ago (or got blocked more than three days ago) stops counting, so a new watch doesn't wake its agent
//! for everything that was already there. Left out: the overseer itself, the writers of other documents, the agents runners work for (the
//! triage agent), ignored sessions and parked ones, except when blocked on a prompt. A session with an entry on Work
//! that starts working again is named too, once per change, so the overseer sees what was answered in its tab. Every three hours without
//! another wake-up it asks for a refresh (tasks due today, stale entries). While Fleetlayer presence says the person is
//! away or asleep, sessions that merely went idle wait and no refresh goes (nobody reads it then); blocked prompts
//! still count, and sessions on Work going idle, at most once an hour each (not starting work again: that isn't the
//! person's answer then). The first refresh after they return covers what finished meanwhile.
//!
//! `/healthz/overseer` fails while the watch has stopped ticking, or while the last wake-up couldn't be delivered for
//! ten minutes, so an uptime checker sees a watch that's up but no longer reaching its agent; and, from the tasks due
//! ([`crate::due`]), while one has stayed off Work two hours after the overseer was told, or the runner's list of
//! them has stopped coming.

use std::time::Duration;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use quietdeck_types::relay::DeliveryKind;
use serde_json::{Value, json};

use crate::db::{Db, now_ms};
use crate::state::AppState;

const TICK: Duration = Duration::from_secs(30);
/// An idle session is named once it has stayed idle this long.
const SETTLE_MS: i64 = 2 * 60 * 1000;
/// At most once per session in this window.
const PER_SESSION_MS: i64 = 5 * 60 * 1000;
/// While the person is away or asleep: at most once per session in this window (a session on Work that runs its own
/// CI watchers flips idle and working all night).
const AWAY_PER_SESSION_MS: i64 = 3600 * 1000;
/// Idle longer than this: no longer a change worth a look (the overseer's own rounds cover what was already there).
const STALE_IDLE_MS: i64 = 6 * 3600 * 1000;
/// Blocked longer than this: left alone too, though the Work tab still shows its prompt.
const STALE_MS: i64 = 3 * 24 * 3600 * 1000;
const REFRESH_MS: i64 = 3 * 3600 * 1000;
/// A session with an entry on Work that started working again this recently is named, so the overseer reads what was
/// just answered in its tab and clears a stale entry at once (Nathan, 28 Nov: "check it as soon as it goes from idle
/// to active as well, to see what I responded in there").
const RESUMED_MS: i64 = 10 * 60 * 1000;
const MAX_NAMED: usize = 8;

pub async fn ticker(state: AppState) {
    loop {
        tokio::time::sleep(TICK).await;
        if let Err(e) = tick(&state, now_ms()).await {
            tracing::warn!(error = %e, "the overseer watch");
            let _ = record_error(&state.db, &e.to_string()).await;
        }
    }
}

/// Whether a session is known to have ended: the deck has seen it, and no session of it (by ID, else by tab on its
/// node) is running. One the deck has never seen isn't known to have ended (its node may not have reported yet).
async fn has_ended(db: &Db, to: &quietdeck_types::action::SessionRef) -> anyhow::Result<bool> {
    let (seen, running): (i64, i64) = match &to.session_id {
        Some(id) => {
            sqlx::query_as(
                "SELECT COUNT(*), COALESCE(SUM(running AND closed_at IS NULL), 0) FROM sessions \
                 WHERE node = ? AND session_id = ?",
            )
            .bind(&to.node)
            .bind(id)
            .fetch_one(db)
            .await?
        }
        None => {
            sqlx::query_as(
                "SELECT COUNT(*), COALESCE(SUM(running AND closed_at IS NULL), 0) FROM sessions \
                 WHERE node = ? AND tab = ?",
            )
            .bind(&to.node)
            .bind(&to.tab)
            .fetch_one(db)
            .await?
        }
    };
    Ok(seen > 0 && running == 0)
}

/// Open cards that only close sessions which have already ended are resolved, so a stale proposal never lingers on
/// Work (Nathan, 29 Nov 2026: an old close card for an ended session sat in "1 proposal isn't on the page yet").
/// The card's writer hears of each. Returns how many.
pub async fn resolve_ended_closes(state: &AppState) -> anyhow::Result<usize> {
    use quietdeck_types::action::{Action, SessionOp};
    let ids: Vec<(i64,)> = sqlx::query_as(
        "SELECT DISTINCT c.id FROM cards c JOIN actions a ON a.card_id = c.id AND a.card_version = c.version \
         WHERE c.state IN ('open', 'failed', 'handed_off') AND a.type = 'session' ORDER BY c.id",
    )
    .fetch_all(&state.db)
    .await?;
    let mut resolved = 0;
    for (id,) in ids {
        let Some(card) = crate::store::cards::get(&state.db, id).await? else { continue };
        let closes: Vec<_> = card
            .input
            .actions
            .iter()
            .map(|a| match a {
                Action::Session { op: SessionOp::Close, to, .. } => Some(to),
                _ => None,
            })
            .collect();
        if closes.is_empty() || closes.iter().any(Option::is_none) {
            continue;
        }
        let mut ended = true;
        for to in closes.iter().flatten() {
            ended &= has_ended(&state.db, to).await?;
        }
        if !ended {
            continue;
        }
        let note = "Its session had already ended, so there was nothing to close.".to_string();
        let how = quietdeck_types::card::CardResolution::HandledElsewhere { note };
        if crate::store::cards::resolve(&state.db, id, &how).await.is_err() {
            continue;
        }
        resolved += 1;
        let to = card.posted_by.address();
        let text = format!(
            "From the deck: close card c_{id} is resolved, because its session had already ended. Drop it from Work."
        );
        let _ = crate::relay::send(&state.db, &state.hub, &to, DeliveryKind::Deck, text).await;
    }
    if resolved > 0 {
        state.changed(quietdeck_types::api::Changed::Cards);
    }
    Ok(resolved)
}

/// A session the overseer should look at.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub node: String,
    pub session_id: String,
    pub tab: String,
    pub status: String,
    pub status_changed_at: i64,
}

/// One pass: for each Work document with a writer, the changes it hasn't been told about, in one message.
pub async fn tick(state: &AppState, now: i64) -> anyhow::Result<()> {
    sqlx::query(
        "INSERT INTO overseer_watch (id, ticked_at) VALUES (1, ?) ON CONFLICT (id) DO UPDATE SET ticked_at = excluded.ticked_at",
    )
    .bind(now)
    .execute(&state.db)
    .await?;
    if let Err(e) = resolve_ended_closes(state).await {
        tracing::warn!(error = %e, "resolving close cards for sessions that have ended");
    }
    // Seen working since it was named: its next idle is new work.
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE overseer_told SET worked = 1 WHERE worked = 0 AND EXISTS (SELECT 1 FROM sessions s \
         WHERE s.node = overseer_told.node AND s.session_id = overseer_told.session_id AND s.status = 'working' \
           AND NOT {})",
        crate::board::ANSWERING_CHECKIN
    )))
    .execute(&state.db)
    .await?;
    let writers: Vec<(String, String)> = sqlx::query_as(
        "SELECT writer_node, writer_tab FROM documents WHERE kind = 'work' AND removed_at IS NULL \
         AND writer_node IS NOT NULL AND writer_tab IS NOT NULL",
    )
    .fetch_all(&state.db)
    .await?;
    for (node, tab) in writers {
        // While the person is away or asleep, sessions merely going idle wait: nobody reads the result overnight
        // (Nathan, 28 Nov). Blocked prompts and sessions on Work still count.
        let away = crate::presence::away();
        let changes = changes_for(state, &node, &tab, now, away).await?;
        let to = format!("{tab}@{node}");
        let (refresh_at,): (Option<i64>,) =
            sqlx::query_as("SELECT refresh_at FROM overseer_watch WHERE id = 1").fetch_one(&state.db).await?;
        let body = if !changes.is_empty() {
            message(&changes, now)
        } else if !away && refresh_at.is_none_or(|at| now - at > REFRESH_MS) {
            "From the deck's overseer watch: a periodic refresh. Bring the Work document up to date: today's tasks \
             (due today or started), entries that are done or no longer relevant, and any snoozed session that's back \
             (`quietdeck marks`), and sessions that finished while the person was away. Then end your turn."
                .to_string()
        } else {
            clear_error_once_reachable(state, &to).await?;
            continue;
        };
        match crate::relay::send(&state.db, &state.hub, &to, DeliveryKind::Deck, body).await {
            Ok(_) => {
                for c in &changes {
                    sqlx::query(
                        "INSERT INTO overseer_told (node, session_id, status, status_changed_at, told_at) \
                         VALUES (?, ?, ?, ?, ?) ON CONFLICT (node, session_id) DO UPDATE SET status = excluded.status, \
                         status_changed_at = excluded.status_changed_at, told_at = excluded.told_at, worked = 0",
                    )
                    .bind(&c.node)
                    .bind(&c.session_id)
                    .bind(&c.status)
                    .bind(c.status_changed_at)
                    .bind(now)
                    .execute(&state.db)
                    .await?;
                }
                sqlx::query(
                    "UPDATE overseer_watch SET told_at = ?, refresh_at = ?, error = NULL, error_at = NULL WHERE id = 1",
                )
                .bind(now)
                .bind(now)
                .execute(&state.db)
                .await?;
            }
            Err(e) => {
                tracing::info!(%to, error = %e, "the overseer didn't get its wake-up");
                record_error(&state.db, &format!("{to}: {e}")).await?;
            }
        }
    }
    if let Err(e) = crate::due::check(state, now).await {
        tracing::warn!(error = %e, "checking the tasks due against Work");
    }
    Ok(())
}

/// A failed wake-up isn't lost: its sessions stay untold and the refresh stays due, so each goes again when it next
/// counts. While nothing does (the person away, so idle sessions and the refresh wait), the health check would go on
/// saying wake-ups fail long after the overseer is back: after pve's planned reboot on 30 Dec 2026 it said so for
/// hours with the node reconnected. So with nothing to send, the error clears once the overseer's session is running
/// on a node connected to the deck.
async fn clear_error_once_reachable(state: &AppState, to: &str) -> anyhow::Result<()> {
    let (error,): (Option<String>,) =
        sqlx::query_as("SELECT error FROM overseer_watch WHERE id = 1").fetch_one(&state.db).await?;
    if error.is_none() {
        return Ok(());
    }
    let Ok(row) = crate::relay::find_target(&state.db, &state.hub, to).await else { return Ok(()) };
    if state.hub.is_connected(&row.node).await {
        tracing::info!(%to, "the overseer is reachable again: its last wake-up's error is cleared");
        sqlx::query("UPDATE overseer_watch SET error = NULL, error_at = NULL WHERE id = 1").execute(&state.db).await?;
    }
    Ok(())
}

async fn record_error(db: &Db, error: &str) -> anyhow::Result<()> {
    // The first failure's time stays until a delivery works, so the health check sees how long it's been failing.
    sqlx::query(
        "INSERT INTO overseer_watch (id, ticked_at, error, error_at) VALUES (1, ?1, ?2, ?1) ON CONFLICT (id) DO \
         UPDATE SET error = ?2, error_at = COALESCE(overseer_watch.error_at, ?1)",
    )
    .bind(now_ms())
    .bind(error)
    .execute(db)
    .await?;
    Ok(())
}

/// Whether a session's new turn is the person's answer. Fleetlayer says what began it when it can: the person typing
/// or answering, or the deck's own message (the Work tab), but not a peer, a webhook or a scheduler. The deck's message
/// that comes while the session owes the status board a check-in is that check-in, however late it arrived. Without
/// Fleetlayer's word, a turn that may be answering a check-in ([`crate::board::ANSWERING_CHECKIN_LATE`]) isn't anyone's
/// answer, and any other is.
fn person_started(turn: Option<&crate::fleet_sessions::Turn>, answering_checkin: bool) -> bool {
    match turn {
        Some(t) => t.by_person() && !(t.from_deck() && answering_checkin),
        None => !answering_checkin,
    }
}

/// The sessions the writer `tab@node` should hear about now. While the person is `away`, an idle session counts only
/// when it has an entry on Work, at most once an hour, and after the first time only when its status board row moved;
/// starting work again doesn't count.
pub async fn changes_for(state: &AppState, node: &str, tab: &str, now: i64, away: bool) -> anyhow::Result<Vec<Change>> {
    let rows: Vec<(String, String, String, String, i64)> = sqlx::query_as(
        "SELECT s.node, s.session_id, s.tab, s.status, s.status_changed_at FROM sessions s \
         WHERE s.running = 1 AND s.tab IS NOT NULL AND s.closed_at IS NULL \
           AND ((s.status IN ('idle', 'done') AND s.status_changed_at <= ?1 - ?2 AND s.status_changed_at > ?1 - ?7) \
                OR (s.status = 'blocked' AND s.status_changed_at > ?1 - ?3)) \
           AND NOT (s.node = ?4 AND s.tab = ?5) \
           AND NOT EXISTS (SELECT 1 FROM documents d WHERE d.removed_at IS NULL AND d.writer_node = s.node \
                           AND d.writer_tab = s.tab) \
           AND (s.status = 'blocked' OR NOT EXISTS (SELECT 1 FROM session_marks m WHERE m.node = s.node \
                AND m.tab = s.tab AND (m.until IS NULL OR m.until > ?1))) \
           AND NOT EXISTS (SELECT 1 FROM overseer_told t WHERE t.node = s.node AND t.session_id = s.session_id \
                AND (t.status_changed_at = s.status_changed_at OR t.told_at > ?1 - ?6 \
                     OR (s.status IN ('idle', 'done') AND t.status IN ('idle', 'done') AND t.worked = 0))) \
         ORDER BY s.status = 'blocked' DESC, s.status_changed_at",
    )
    .bind(now)
    .bind(SETTLE_MS)
    .bind(STALE_MS)
    .bind(node)
    .bind(tab)
    .bind(if away { AWAY_PER_SESSION_MS } else { PER_SESSION_MS })
    .bind(STALE_IDLE_MS)
    .fetch_all(&state.db)
    .await?;
    // Sessions with an entry on the writer's Work document that just started working again: someone answered them
    // (often Nathan, in their own tab), so the entry may be stale. Named once per change, whatever the five-minute
    // spacing, since that's when the entry goes out of date.
    let on_work = sessions_on_work(&state.db, node, tab).await?;
    let mut rows = rows;
    if away {
        rows.retain(|(n, _, t, status, _)| status == "blocked" || on_work.contains(&format!("{t}@{n}")));
        // And once it has been named, only when its row on the status board moved since: a session that wakes itself
        // on a timer (a /loop wake-up, a CI watcher) and finds nothing goes idle again with nothing new, and Fleetlayer
        // can't say what started such a turn (2 Dec 2026: `visualci subdomains` was named every hour overnight).
        let mut kept = Vec::with_capacity(rows.len());
        for row in rows {
            if row.3 == "blocked" || moved_since_told(&state.db, &row.0, &row.1).await? {
                kept.push(row);
            }
        }
        rows = kept;
    }
    // While the person is away or asleep, a session starting work again isn't their answer (presence turns
    // semi_present when they look at their phone).
    if !on_work.is_empty() && !away {
        let resumed: Vec<(String, String, String, String, i64, bool)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT s.node, s.session_id, s.tab, s.status, s.status_changed_at, {} FROM sessions s \
             WHERE s.running = 1 AND s.tab IS NOT NULL AND s.closed_at IS NULL AND s.status = 'working' \
               AND s.status_changed_at > ?1 - ?2 \
               AND NOT EXISTS (SELECT 1 FROM overseer_told t WHERE t.node = s.node AND t.session_id = s.session_id \
                    AND t.status_changed_at = s.status_changed_at) \
             ORDER BY s.status_changed_at",
            crate::board::ANSWERING_CHECKIN_LATE
        )))
        .bind(now)
        .bind(RESUMED_MS)
        .fetch_all(&state.db)
        .await?;
        let live = crate::board::live(state).await;
        rows.extend(
            resumed
                .into_iter()
                .filter(|(n, id, t, _, at, answering)| {
                    on_work.contains(&format!("{t}@{n}"))
                        && person_started(live.as_ref().and_then(|l| l.turn_near(n, id, *at)), *answering)
                })
                .map(|(n, id, t, status, at, _)| (n, id, t, status, at)),
        );
    }
    // The agents runners work for (the triage agent) aren't the overseer's to watch.
    let runner_agents = runner_agents(&state.db).await?;
    Ok(rows
        .into_iter()
        .filter(|(n, _, t, _, _)| !runner_agents.iter().any(|(rn, rt)| rn == n && rt == t))
        // Tabs that aren't real work (test rigs at a prompt on purpose).
        .filter(|(_, _, t, _, _)| !state.config.status.skips(t))
        .take(MAX_NAMED)
        .map(|(node, session_id, tab, status, status_changed_at)| Change {
            node,
            session_id,
            tab,
            status,
            status_changed_at,
        })
        .collect())
}

/// Whether a session has news for the overseer while the person is away: never named yet, or its status board row was
/// updated after it last was.
async fn moved_since_told(db: &Db, node: &str, session_id: &str) -> sqlx::Result<bool> {
    let (moved,): (bool,) = sqlx::query_as(
        "SELECT NOT EXISTS (SELECT 1 FROM overseer_told t WHERE t.node = ?1 AND t.session_id = ?2) \
             OR EXISTS (SELECT 1 FROM overseer_told t JOIN board_rows r ON r.node = t.node \
                        AND r.session_id = t.session_id WHERE t.node = ?1 AND t.session_id = ?2 \
                        AND r.updated_at > t.told_at)",
    )
    .bind(node)
    .bind(session_id)
    .fetch_one(db)
    .await?;
    Ok(moved)
}

/// The sessions the writer's open Work report has entries for: every `<Session name="<tab>@<node>"/>` line in it.
async fn sessions_on_work(db: &Db, node: &str, tab: &str) -> anyhow::Result<Vec<String>> {
    let markdown: Option<(String,)> = sqlx::query_as(
        "SELECT r.markdown FROM reports r JOIN documents d ON d.id = r.document_id WHERE r.closed_at IS NULL \
         AND d.kind = 'work' AND d.removed_at IS NULL AND d.writer_node = ? AND d.writer_tab = ? \
         ORDER BY r.id DESC LIMIT 1",
    )
    .bind(node)
    .bind(tab)
    .fetch_optional(db)
    .await?;
    let Some((markdown,)) = markdown else { return Ok(vec![]) };
    Ok(quietdeck_types::report::session_names(&markdown))
}

async fn runner_agents(db: &Db) -> anyhow::Result<Vec<(String, String)>> {
    let rows: Vec<(String, String)> =
        sqlx::query_as("SELECT name, runner_info FROM nodes WHERE runner_info IS NOT NULL AND revoked_at IS NULL")
            .fetch_all(db)
            .await?;
    let mut out = vec![];
    for (name, info) in rows {
        if let Ok(info) = serde_json::from_str::<quietdeck_types::node::RunnerInfo>(&info) {
            out.push(info.agent(&name));
        }
    }
    Ok(out)
}

fn message(changes: &[Change], now: i64) -> String {
    let lines: Vec<String> = changes
        .iter()
        .map(|c| {
            let mins = (now - c.status_changed_at).max(0) / 60_000;
            match c.status.as_str() {
                "blocked" => format!("- `{}@{}` is blocked on a prompt (for {mins} min)", c.tab, c.node),
                "working" => format!(
                    "- `{}@{}` started working again {mins} min ago: read what was just answered in its tab, and \
                     take its Work entry off or rewrite it if that settled it",
                    c.tab, c.node
                ),
                _ => format!("- `{}@{}` went idle {mins} min ago", c.tab, c.node),
            }
        })
        .collect();
    format!(
        "From the deck's overseer watch: {} to look at.\n{}\n\nFor each, read Fleetlayer's summary first, then only \
         what's new in its transcript if you need detail, and skip one that still has a CI watcher or another \
         background task running. Update the Work document (`quietdeck report show --doc work`, then `report set`).",
        if changes.len() == 1 { "a session" } else { "sessions" },
        lines.join("\n")
    )
}

/// `/healthz/overseer`: 200 while the watch ticks and its wake-ups are delivered; 503 otherwise, saying why. 200 with
/// `"watching": false` on a deck with no Work document.
pub async fn health(State(state): State<AppState>) -> (StatusCode, Json<Value>) {
    match report(&state.db, now_ms()).await {
        Ok((ok, body)) => (if ok { StatusCode::OK } else { StatusCode::SERVICE_UNAVAILABLE }, Json(body)),
        Err(e) => (StatusCode::SERVICE_UNAVAILABLE, Json(json!({"ok": false, "problems": [e.to_string()]}))),
    }
}

pub async fn report(db: &Db, now: i64) -> anyhow::Result<(bool, Value)> {
    let (docs,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM documents WHERE kind = 'work' AND removed_at IS NULL AND writer_node IS NOT NULL",
    )
    .fetch_one(db)
    .await?;
    type Row = (i64, Option<i64>, Option<String>, Option<i64>, Option<i64>);
    let row: Option<Row> =
        sqlx::query_as("SELECT ticked_at, told_at, error, error_at, due_listed_at FROM overseer_watch WHERE id = 1")
            .fetch_optional(db)
            .await?;
    let iso = |ms: i64| jiff::Timestamp::from_millisecond(ms).map(|t| t.to_string()).unwrap_or_default();
    let mut problems = vec![];
    if docs > 0 {
        match row.as_ref().map(|r| r.0) {
            Some(at) if now - at <= 3 * TICK.as_millis() as i64 => {}
            Some(at) => problems.push(format!("the watch hasn't ticked since {}", iso(at))),
            None => problems.push("the watch hasn't ticked since the deck started".into()),
        }
        if let Some((_, _, Some(error), Some(since), _)) = &row
            && now - since > 10 * 60 * 1000
        {
            problems.push(format!("wake-ups have failed since {}: {error}", iso(*since)));
        }
    }
    if let Some(p) = crate::board::problem(now) {
        problems.push(p);
    }
    let (due_problems, due_missing) = crate::due::problems(db, now).await?;
    if docs > 0 {
        problems.extend(due_problems);
    }
    let ok = problems.is_empty();
    Ok((
        ok,
        json!({
            "ok": ok,
            "watching": docs > 0,
            "ticked_at": row.as_ref().map(|r| iso(r.0)),
            "told_at": row.as_ref().and_then(|r| r.1).map(iso),
            "error": row.as_ref().and_then(|r| r.2.clone()),
            "due_missing": due_missing,
            // When the runner's list of tasks due last came (runner.due_watch), null until the first one.
            "due_listed_at": row.as_ref().and_then(|r| r.4).map(iso),
            "problems": problems,
        }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use quietdeck_types::document::{DocumentAdd, DocumentKind, MarkKind, SessionMarkSet};

    async fn session(state: &AppState, id: &str, tab: &str, status: &str, changed: i64) {
        sqlx::query(
            "INSERT OR REPLACE INTO sessions (node, session_id, agent, tab, status, status_changed_at, running, pushed_at) \
             VALUES ('laptop', ?, 'claude', ?, ?, ?, 1, ?)",
        )
        .bind(id)
        .bind(tab)
        .bind(status)
        .bind(changed)
        .bind(changed)
        .execute(&state.db)
        .await
        .unwrap();
    }

    #[test]
    fn fleetlayers_turn_decides_and_the_deck_message_owed_a_check_in_is_the_check_in() {
        let turn = |cause: &str, from: Option<&str>| crate::fleet_sessions::Turn {
            cause: cause.into(),
            at: jiff::Timestamp::now(),
            from: from.map(str::to_string),
        };
        let typed = turn("person", None);
        let deck = turn("message", Some("Quietdeck"));
        let peer = turn("message", Some("billing@laptop"));
        assert!(person_started(Some(&typed), true), "typed in the tab, even right after a check-in");
        assert!(person_started(Some(&deck), false), "the Work tab's message");
        assert!(!person_started(Some(&deck), true), "the deck's message while a check-in is owed: the check-in");
        assert!(!person_started(Some(&peer), false), "a peer's message");
        assert!(person_started(None, false), "no word from Fleetlayer");
        assert!(!person_started(None, true), "no word, and a check-in owed");
    }

    #[tokio::test]
    async fn a_close_card_for_a_session_that_has_ended_resolves_itself() {
        let state = AppState::for_tests().await;
        let me =
            quietdeck_types::action::SessionRef { node: "laptop".into(), tab: "overseer".into(), session_id: None };
        let close = |thread: &str, tab: &str| -> quietdeck_types::card::CardInput {
            serde_json::from_value(json!({
                "account": "work", "thread_key": thread, "subject": "s", "summary": "x", "section": "archive_list",
                "reason": "r", "actions": [{"type": "session", "op": "close", "to": {"node": "laptop", "tab": tab}}]}))
            .unwrap()
        };
        let add = |input| {
            let (state, me) = (state.clone(), me.clone());
            async move {
                crate::store::cards::add(&state.db, &me, &input, quietdeck_types::card::CardState::Open, None)
                    .await
                    .unwrap()
                    .card
                    .id
            }
        };
        session(&state, "s1", "old", "done", now_ms()).await;
        let old = add(close("t1", "old")).await;
        let unseen = add(close("t2", "never seen")).await;
        // Still running: the proposal stands.
        assert_eq!(resolve_ended_closes(&state).await.unwrap(), 0);
        sqlx::query("UPDATE sessions SET running = 0, closed_at = 1 WHERE session_id = 's1'")
            .execute(&state.db)
            .await
            .unwrap();
        assert_eq!(resolve_ended_closes(&state).await.unwrap(), 1);
        let state_of = |id| {
            let db = state.db.clone();
            async move { crate::store::cards::get(&db, id).await.unwrap().unwrap().state }
        };
        assert_eq!(state_of(old).await, quietdeck_types::card::CardState::HandledElsewhere);
        // Nothing was closed by Quietdeck: its default gets the neutral mark, not the check (sc-11157).
        assert_eq!(crate::store::cards::marks_of(&state.db, &[old]).await.unwrap(), (vec![], vec![old]));
        // A session the deck has never seen isn't known to have ended.
        assert_eq!(state_of(unseen).await, quietdeck_types::card::CardState::Open);
    }

    #[tokio::test]
    async fn settled_idle_and_blocked_sessions_are_named_once_and_marks_are_respected() {
        let mut state = AppState::for_tests().await;
        let mut config = (*state.config).clone();
        config.status.skip_tabs = vec!["say-rig-*".into()];
        state.config = std::sync::Arc::new(config);
        let now = now_ms();
        crate::documents::add(
            &state,
            DocumentAdd {
                slug: "work".into(),
                name: "Work".into(),
                tab: "Work".into(),
                kind: DocumentKind::Work,
                writer_node: Some("laptop".into()),
                writer_tab: Some("overseer".into()),
                position: None,
            },
        )
        .await
        .unwrap();
        session(&state, "s1", "search", "idle", now - 5 * 60_000).await;
        session(&state, "s2", "billing", "idle", now - 30_000).await; // not settled yet
        session(&state, "s3", "onboarding", "blocked", now - 10_000).await;
        session(&state, "s4", "old", "idle", now - 7 * 3_600_000).await; // idle for hours
        session(&state, "s5", "overseer", "idle", now - 5 * 60_000).await; // itself
        session(&state, "s6", "sso", "idle", now - 5 * 60_000).await; // parked
        session(&state, "s7", "talira worker", "blocked", now - 5 * 60_000).await; // ignored, but blocked
        session(&state, "s8", "say-rig-probe", "blocked", now - 5 * 60_000).await; // a test rig: status.skip_tabs
        let mark =
            |tab: &str, mark| SessionMarkSet { node: "laptop".into(), tab: tab.into(), mark, until: None, note: None };
        crate::documents::mark_set(&state, mark("sso", MarkKind::Parked)).await.unwrap();
        crate::documents::mark_set(&state, mark("talira worker", MarkKind::Ignored)).await.unwrap();
        let tabs = |c: Vec<Change>| c.into_iter().map(|c| c.tab).collect::<Vec<_>>();
        let first = changes_for(&state, "laptop", "overseer", now, false).await.unwrap();
        assert_eq!(tabs(first.clone()), vec!["talira worker", "onboarding", "search"]);
        // While the person is away or asleep, a session that merely went idle waits; blocked prompts still count.
        let away = changes_for(&state, "laptop", "overseer", now, true).await.unwrap();
        assert_eq!(tabs(away), vec!["talira worker", "onboarding"]);
        assert!(message(&first, now).contains("`onboarding@laptop` is blocked on a prompt"));
        // Told: not again for the same change.
        for c in &first {
            sqlx::query("INSERT INTO overseer_told (node, session_id, status, status_changed_at, told_at) VALUES (?, ?, ?, ?, ?)")
                .bind(&c.node)
                .bind(&c.session_id)
                .bind(&c.status)
                .bind(c.status_changed_at)
                .bind(now - 10 * 60_000)
                .execute(&state.db)
                .await
                .unwrap();
        }
        assert!(changes_for(&state, "laptop", "overseer", now, false).await.unwrap().is_empty());
        // idle to done at the same moment (herdr reports both) isn't a new change.
        sqlx::query("UPDATE sessions SET status = 'done' WHERE session_id = 's1'").execute(&state.db).await.unwrap();
        assert!(changes_for(&state, "laptop", "overseer", now, false).await.unwrap().is_empty());
        // done, then idle a few minutes later (seen in herdr): no new work, not named.
        session(&state, "s1", "search", "idle", now - 3 * 60_000).await;
        assert!(changes_for(&state, "laptop", "overseer", now, false).await.unwrap().is_empty());
        // It works again (a tick sees it), then goes idle: a new change.
        session(&state, "s1", "search", "working", now - 2 * 60_000).await;
        sqlx::query("UPDATE overseer_told SET worked = 1 WHERE session_id = 's1'").execute(&state.db).await.unwrap();
        session(&state, "s1", "search", "idle", now - 3 * 60_000 + 1).await;
        assert_eq!(tabs(changes_for(&state, "laptop", "overseer", now, false).await.unwrap()), vec!["search"]);
    }

    #[tokio::test]
    async fn a_session_with_a_work_entry_that_starts_working_again_is_named_once() {
        let state = AppState::for_tests().await;
        let now = now_ms();
        let doc = crate::documents::add(
            &state,
            DocumentAdd {
                slug: "work".into(),
                name: "Work".into(),
                tab: "Work".into(),
                kind: DocumentKind::Work,
                writer_node: Some("laptop".into()),
                writer_tab: Some("overseer".into()),
                position: None,
            },
        )
        .await
        .unwrap();
        let overseer =
            quietdeck_types::action::SessionRef { node: "laptop".into(), tab: "overseer".into(), session_id: None };
        let md = "1. **`security`** asks to send batch 5.\n   <Question id=\"q_5\"/>\n   \
                  <Session name=\"security@laptop\"/>\n";
        let set = quietdeck_types::report::ReportSet {
            markdown: md.into(),
            base: None,
            new: false,
            change: None,
            allow_shrink: false,
        };
        crate::reports::set(&state, &overseer, &doc, set).await.unwrap();
        session(&state, "s1", "security", "working", now - 60_000).await; // on Work, just answered in its tab
        session(&state, "s2", "search", "working", now - 60_000).await; // not on Work
        session(&state, "s3", "security", "working", now - 20 * 60_000).await; // too long ago
        sqlx::query("UPDATE sessions SET node = 'laptop', tab = 'old security' WHERE session_id = 's3'")
            .execute(&state.db)
            .await
            .unwrap();
        let first = changes_for(&state, "laptop", "overseer", now, false).await.unwrap();
        assert_eq!(first.iter().map(|c| c.session_id.as_str()).collect::<Vec<_>>(), ["s1"]);
        let away = changes_for(&state, "laptop", "overseer", now, true).await.unwrap();
        assert!(away.is_empty(), "starting work again isn't the person's answer while they're away: {away:?}");
        // A turn that started a minute after the status board's check-in is the answer to it, not his.
        let s1_node: (String,) =
            sqlx::query_as("SELECT node FROM sessions WHERE session_id = 's1'").fetch_one(&state.db).await.unwrap();
        sqlx::query("INSERT INTO board_watch (node, session_id, checkin_at) VALUES (?, 's1', ?)")
            .bind(&s1_node.0)
            .bind(now - 2 * 60_000)
            .execute(&state.db)
            .await
            .unwrap();
        assert!(changes_for(&state, "laptop", "overseer", now, false).await.unwrap().is_empty(), "a check-in reply");
        // A check-in that reached the session late (sent 15 minutes before its turn started) still is, while the
        // session hasn't answered it on the board.
        sqlx::query("UPDATE board_watch SET checkin_at = ?").bind(now - 16 * 60_000).execute(&state.db).await.unwrap();
        assert!(changes_for(&state, "laptop", "overseer", now, false).await.unwrap().is_empty(), "a late check-in");
        // Once it has answered (its row updated after the check-in, before this turn), the new turn is someone's.
        sqlx::query("INSERT INTO board_rows (node, session_id, title, updated_at) VALUES (?, 's1', 'Security', ?)")
            .bind(&s1_node.0)
            .bind(now - 10 * 60_000)
            .execute(&state.db)
            .await
            .unwrap();
        assert_eq!(changes_for(&state, "laptop", "overseer", now, false).await.unwrap().len(), 1, "answered already");
        sqlx::query("DELETE FROM board_rows").execute(&state.db).await.unwrap();
        // Past half an hour, an unanswered check-in no longer explains a turn.
        sqlx::query("UPDATE board_watch SET checkin_at = ?").bind(now - 32 * 60_000).execute(&state.db).await.unwrap();
        assert_eq!(changes_for(&state, "laptop", "overseer", now, false).await.unwrap().len(), 1, "too long ago");
        sqlx::query("DELETE FROM board_watch").execute(&state.db).await.unwrap();
        assert!(message(&first, now).contains("`security@laptop` started working again"), "{}", message(&first, now));
        sqlx::query("INSERT INTO overseer_told (node, session_id, status, status_changed_at, told_at) VALUES ('laptop', 's1', 'working', ?, ?)")
            .bind(now - 60_000)
            .bind(now)
            .execute(&state.db)
            .await
            .unwrap();
        assert!(changes_for(&state, "laptop", "overseer", now, false).await.unwrap().is_empty(), "once per change");
        // It goes idle 10 minutes after it was named: named again now, but while the person is away, once an hour.
        session(&state, "s1", "security", "idle", now - 3 * 60_000).await;
        sqlx::query("UPDATE overseer_told SET told_at = ? WHERE session_id = 's1'")
            .bind(now - 10 * 60_000)
            .execute(&state.db)
            .await
            .unwrap();
        assert!(changes_for(&state, "laptop", "overseer", now, true).await.unwrap().is_empty(), "once an hour");
        let back = changes_for(&state, "laptop", "overseer", now, false).await.unwrap();
        assert_eq!(back.iter().map(|c| c.session_id.as_str()).collect::<Vec<_>>(), ["s1"]);
        // An hour on, it's idle again after waking itself (a /loop timer) with nothing new: while the person is away,
        // that waits until its status board row moves.
        sqlx::query("UPDATE overseer_told SET told_at = ? WHERE session_id = 's1'")
            .bind(now - 2 * 3_600_000)
            .execute(&state.db)
            .await
            .unwrap();
        assert!(changes_for(&state, "laptop", "overseer", now, true).await.unwrap().is_empty(), "nothing new");
        sqlx::query("INSERT INTO board_rows (node, session_id, title, updated_at) VALUES (?, 's1', 'Security', ?)")
            .bind(&s1_node.0)
            .bind(now - 30 * 60_000)
            .execute(&state.db)
            .await
            .unwrap();
        let moved = changes_for(&state, "laptop", "overseer", now, true).await.unwrap();
        assert_eq!(moved.iter().map(|c| c.session_id.as_str()).collect::<Vec<_>>(), ["s1"], "its row moved");
    }

    #[tokio::test]
    async fn the_health_check_fails_when_wake_ups_keep_failing() {
        let state = AppState::for_tests().await;
        let now = now_ms();
        assert!(report(&state.db, now).await.unwrap().0, "nothing to watch is fine");
        sqlx::query("INSERT INTO documents (slug, name, tab, kind, writer_node, writer_tab, created_at) VALUES ('work', 'Work', 'Work', 'work', 'laptop', 'overseer', 0)")
            .execute(&state.db)
            .await
            .unwrap();
        assert!(!report(&state.db, now).await.unwrap().0, "never ticked");
        tick(&state, now).await.unwrap();
        // The overseer isn't running, so the refresh couldn't be delivered: an error, but not yet for ten minutes.
        let (ok, body) = report(&state.db, now).await.unwrap();
        assert!(ok, "{body}");
        assert!(body["error"].as_str().is_some());
        sqlx::query("UPDATE overseer_watch SET error_at = ?").bind(now - 11 * 60_000).execute(&state.db).await.unwrap();
        assert!(!report(&state.db, now).await.unwrap().0);
    }

    #[tokio::test]
    async fn a_failed_wake_up_stops_failing_the_health_check_once_the_overseer_is_reachable() {
        let state = AppState::for_tests().await;
        let now = now_ms();
        sqlx::query("INSERT INTO documents (slug, name, tab, kind, writer_node, writer_tab, created_at) VALUES ('work', 'Work', 'Work', 'work', 'laptop', 'overseer', 0)")
            .execute(&state.db)
            .await
            .unwrap();
        session(&state, "o1", "overseer", "idle", now - 60_000).await;
        // A wake-up failed eleven minutes ago (the node was offline), and nothing is due now: the refresh just went.
        sqlx::query(
            "INSERT INTO overseer_watch (id, ticked_at, refresh_at, error, error_at) VALUES (1, ?1, ?1, 'overseer@laptop: offline', ?2)",
        )
        .bind(now)
        .bind(now - 11 * 60_000)
        .execute(&state.db)
        .await
        .unwrap();
        tick(&state, now).await.unwrap();
        assert!(!report(&state.db, now).await.unwrap().0, "still failing while the node is away");
        let _reg = state.hub.register("laptop").await;
        tick(&state, now).await.unwrap();
        let (ok, body) = report(&state.db, now).await.unwrap();
        assert!(ok, "{body}");
        assert!(body["error"].is_null(), "{body}");
    }
}
