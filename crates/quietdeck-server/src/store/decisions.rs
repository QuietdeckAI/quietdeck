//! Decisions: Approve All and its undo window, release, Stop, Retry, the agent's `decisions take`, and the actions'
//! start and report.
//!
//! A decision names the card version the person saw. Release checks it again, so an approval of version 2 never
//! releases version 3's actions. Released actions go only to the agent that posted the card or to
//! that agent's runner, and an action runs only after `action start`, which Stop makes fail.

use quietdeck_types::SessionRef;
use quietdeck_types::card::{
    ActionRecord, ActionReport, ActionResult, ActionStatus, Card, CardSection, CardState, Decision, DecisionKind,
    Released, RunBy,
};
use quietdeck_types::decision::{ApproveAll, Approving, CardDecision, Decide, ReportReceipt, Skipped, StopResult};

use crate::db::{Db, enum_str, from_json, json, now_ms, parse_enum, ts, ts_opt};
use crate::error::AppError;
use crate::store::cards;

fn new_batch_id() -> String {
    format!("b_{}", hex::encode(crate::auth::random_bytes::<8>()))
}

/// Record an Approve All (or one card's adjustment, sent the same way). Nothing is released until the undo window
/// ends; the batch is released then by [`release_due`].
pub async fn approve_all(db: &Db, req: &ApproveAll, undo_seconds: u32) -> Result<Approving, AppError> {
    // Tests approve what they just posted; the settle window has a test of its own.
    let settle = if cfg!(test) {
        Settle { on_screen_ms: 0, off_screen_ms: 0 }
    } else {
        Settle {
            on_screen_ms: quietdeck_types::reading::SETTLE_ON_SCREEN_MS,
            off_screen_ms: quietdeck_types::reading::SETTLE_OFF_SCREEN_MS,
        }
    };
    approve_all_settling(db, req, undo_seconds, settle).await
}

/// How recently a card may have changed and still be swept up by a plain Approve All: shorter for a card whose
/// default was on screen at the click (`ApproveAll::on_screen`), since he could see it change.
#[derive(Debug, Clone, Copy)]
pub struct Settle {
    pub on_screen_ms: i64,
    pub off_screen_ms: i64,
}

/// [`approve_all`] with the settle window given: a plain approval leaves out a card that changed within it.
pub async fn approve_all_settling(
    db: &Db,
    req: &ApproveAll,
    undo_seconds: u32,
    settle: Settle,
) -> Result<Approving, AppError> {
    for d in &req.cards {
        d.check().map_err(|e| AppError::BadRequest(format!("card {}: {e}", d.card_id)))?;
        if !matches!(d.kind, DecisionKind::Approve | DecisionKind::Edit | DecisionKind::Adjust) {
            return Err(AppError::BadRequest(format!(
                "card {}: {} isn't an Approve All decision (send it on its own)",
                d.card_id,
                enum_str(&d.kind)
            )));
        }
        if d.kind == DecisionKind::Adjust && d.text.is_none() {
            return Err(AppError::BadRequest(format!("card {}: an adjustment needs its text", d.card_id)));
        }
        if d.kind == DecisionKind::Edit && d.fields.is_none() {
            return Err(AppError::BadRequest(format!("card {}: an edit needs the edited actions", d.card_id)));
        }
    }
    let now = now_ms();
    let release_after = now + i64::from(undo_seconds) * 1000;
    let batch = new_batch_id();
    let mut tx = crate::db::write_tx(db).await?;
    sqlx::query("INSERT INTO decision_batches (id, timeline, release_after, created_at) VALUES (?, ?, ?, ?)")
        .bind(&batch)
        .bind(json(&req.timeline))
        .bind(release_after)
        .bind(now)
        .execute(&mut *tx)
        .await?;
    let mut decided = Vec::new();
    let mut skipped = Vec::new();
    for d in &req.cards {
        let on_screen = req.on_screen.as_ref().is_some_and(|ids| ids.contains(&d.card_id));
        let settle_ms = if on_screen { settle.on_screen_ms } else { settle.off_screen_ms };
        match why_not(&mut tx, d, settle_ms).await? {
            Some(reason) => skipped.push(Skipped { card_id: d.card_id, reason }),
            None => {
                sqlx::query(
                    "INSERT INTO decisions (card_id, card_version, kind, fields, text, release_after, batch, at) \
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(d.card_id)
                .bind(d.version)
                .bind(enum_str(&d.kind))
                .bind(d.fields.as_ref().map(json))
                .bind(&d.text)
                .bind(release_after)
                .bind(&batch)
                .bind(now)
                .execute(&mut *tx)
                .await?;
                decided.push(d.card_id);
            }
        }
    }
    if decided.is_empty() && req.timeline.is_empty() {
        // Every card was skipped: nothing to release or undo, so no batch.
        tx.rollback().await?;
        return Ok(Approving { batch, release_at: ts(now), cards: decided, skipped });
    }
    tx.commit().await?;
    Ok(Approving { batch, release_at: ts(release_after), cards: decided, skipped })
}

/// Why Approve All leaves this card alone, if it does.
async fn why_not(tx: &mut sqlx::SqliteConnection, d: &CardDecision, settle: i64) -> anyhow::Result<Option<String>> {
    let row: Option<(i64, String, String, i64)> =
        sqlx::query_as("SELECT version, state, section, updated_at FROM cards WHERE id = ?")
            .bind(d.card_id)
            .fetch_optional(&mut *tx)
            .await?;
    let Some((version, state, section, updated_at)) = row else { return Ok(Some("no such card".into())) };
    if version != d.version {
        return Ok(Some(format!("changed: version {version} is newer than the one on screen")));
    }
    // Nobody can have read what changed a moment ago: a plain Approve All leaves it for the next look. An edit or a
    // typed adjustment is the person acting on that card, so it goes ahead.
    if d.kind == DecisionKind::Approve && settle > 0 {
        let now = now_ms();
        let report_changed: (Option<i64>,) = sqlx::query_as(
            "SELECT MAX(at) FROM report_changes WHERE at > ? AND EXISTS \
             (SELECT 1 FROM json_each(report_changes.cards) WHERE json_each.value = ?)",
        )
        .bind(now - settle)
        .bind(d.card_id)
        .fetch_one(&mut *tx)
        .await?;
        let changed_at = [Some(updated_at).filter(|t| *t > now - settle), report_changed.0].into_iter().flatten().max();
        if let Some(at) = changed_at {
            let secs = ((now - at) as f64 / 1000.0).round().max(1.0) as i64;
            return Ok(Some(format!(
                "changed {secs} second{} before you clicked: read it, then approve it",
                if secs == 1 { "" } else { "s" }
            )));
        }
    }
    let state: CardState = parse_enum(&state)?;
    let section: CardSection = parse_enum(&section)?;
    let reason = match state {
        CardState::Revising => Some("the agent is revising it"),
        CardState::Later => Some("left for later"),
        CardState::Approved | CardState::Executing => Some("already approved"),
        CardState::Failed => Some("an action failed: use Retry"),
        CardState::Done | CardState::Automatic => Some("already done"),
        CardState::Open | CardState::HandedOff | CardState::HandledElsewhere => None,
    };
    if let Some(r) = reason {
        return Ok(Some(r.into()));
    }
    if section == CardSection::Suggestion && d.text.is_none() && d.fields.is_none() {
        return Ok(Some("a suggestion: it's approved only on its own".into()));
    }
    // A card that proposes no actions (a thread he keeps in his inbox, one only to read) is approved like any other
    // and closes: after Approve All the Inbox is empty (Nathan, 27 Nov 2026).
    let pending: Option<(i64,)> = sqlx::query_as(
        "SELECT id FROM decisions WHERE card_id = ? AND card_version = ? AND released_at IS NULL \
         AND kind IN ('approve', 'edit', 'adjust') LIMIT 1",
    )
    .bind(d.card_id)
    .bind(d.version)
    .fetch_optional(&mut *tx)
    .await?;
    if pending.is_some() {
        return Ok(Some("already waiting to be released".into()));
    }
    Ok(None)
}

/// Cancel a batch still in its undo window.
pub async fn undo(db: &Db, batch: &str) -> Result<(), AppError> {
    let res = sqlx::query("DELETE FROM decision_batches WHERE id = ? AND released_at IS NULL")
        .bind(batch)
        .execute(db)
        .await?;
    if res.rows_affected() == 0 {
        let exists: Option<(i64,)> =
            sqlx::query_as("SELECT 1 FROM decision_batches WHERE id = ?").bind(batch).fetch_optional(db).await?;
        return Err(match exists {
            Some(_) => AppError::Conflict("too late to undo: it's released (use Stop)".into()),
            None => AppError::NotFound(format!("no batch {batch}")),
        });
    }
    Ok(())
}

/// When the next batch is due, if one is waiting.
pub async fn next_due(db: &Db) -> anyhow::Result<Option<i64>> {
    let row: (Option<i64>,) =
        sqlx::query_as("SELECT MIN(release_after) FROM decision_batches WHERE released_at IS NULL")
            .fetch_one(db)
            .await?;
    Ok(row.0)
}

/// A session with released decisions to take.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Waiting {
    pub node: String,
    pub tab: String,
    pub decisions: usize,
}

/// Release every batch whose undo window has ended. Returns who now has decisions to take.
pub async fn release_due(db: &Db) -> anyhow::Result<Vec<Waiting>> {
    let now = now_ms();
    let batches: Vec<(String, String)> =
        sqlx::query_as("SELECT id, timeline FROM decision_batches WHERE released_at IS NULL AND release_after <= ?")
            .bind(now)
            .fetch_all(db)
            .await?;
    let mut waiting: std::collections::BTreeMap<(String, String), usize> = Default::default();
    let mut touched = Vec::new();
    for (batch, timeline) in batches {
        let mut tx = crate::db::write_tx(db).await?;
        let claimed = sqlx::query("UPDATE decision_batches SET released_at = ? WHERE id = ? AND released_at IS NULL")
            .bind(now)
            .bind(&batch)
            .execute(&mut *tx)
            .await?;
        if claimed.rows_affected() == 0 {
            continue;
        }
        let ids: Vec<i64> = from_json(&timeline)?;
        for id in ids {
            sqlx::query("UPDATE timeline_entries SET read_at = ? WHERE id = ? AND read_at IS NULL")
                .bind(now)
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        let decisions: Vec<(i64, i64, i64, String, Option<String>)> =
            sqlx::query_as("SELECT id, card_id, card_version, kind, fields FROM decisions WHERE batch = ? ORDER BY id")
                .bind(&batch)
                .fetch_all(&mut *tx)
                .await?;
        for (id, card_id, version, kind, fields) in decisions {
            let kind: DecisionKind = parse_enum(&kind)?;
            let fields: Option<Vec<quietdeck_types::Action>> = fields.as_deref().map(from_json).transpose()?;
            if let Some(who) = release_one(&mut tx, id, card_id, version, kind, fields, now).await? {
                *waiting.entry(who).or_default() += 1;
            }
            touched.push(card_id);
        }
        tx.commit().await?;
    }
    for card_id in touched {
        cards::refresh_state(db, card_id).await?;
    }
    Ok(waiting.into_iter().map(|((node, tab), decisions)| Waiting { node, tab, decisions }).collect())
}

/// Release one decision inside its batch's transaction. Returns the posting agent when it has something to take.
async fn release_one(
    tx: &mut sqlx::SqliteConnection,
    id: i64,
    card_id: i64,
    version: i64,
    kind: DecisionKind,
    fields: Option<Vec<quietdeck_types::Action>>,
    now: i64,
) -> anyhow::Result<Option<(String, String)>> {
    let (current, state, node, tab): (i64, String, String, String) =
        sqlx::query_as("SELECT version, state, posted_node, posted_tab FROM cards WHERE id = ?")
            .bind(card_id)
            .fetch_one(&mut *tx)
            .await?;
    let state: CardState = parse_enum(&state)?;
    let skip = if current != version {
        Some(format!("version {current} arrived during the undo window"))
    } else if matches!(state, CardState::Later | CardState::Done | CardState::Automatic | CardState::Revising) {
        Some(format!("the card became {} during the undo window", enum_str(&state)))
    } else {
        None
    };
    if let Some(reason) = skip {
        sqlx::query("UPDATE decisions SET released_at = ?, skipped = ? WHERE id = ?")
            .bind(now)
            .bind(reason)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        return Ok(None);
    }
    sqlx::query("UPDATE decisions SET released_at = ? WHERE id = ?").bind(now).bind(id).execute(&mut *tx).await?;

    if kind == DecisionKind::Adjust {
        sqlx::query("UPDATE cards SET state = 'revising', updated_at = ? WHERE id = ?")
            .bind(now)
            .bind(card_id)
            .execute(&mut *tx)
            .await?;
        return Ok(Some((node, tab)));
    }
    if state == CardState::HandledElsewhere {
        // Seen: it leaves the archive list. Nothing to run.
        return Ok(None);
    }
    if let Some(fields) = fields {
        let ran: (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM actions WHERE card_id = ? AND card_version = ? \
             AND status NOT IN ('pending', 'stopped')",
        )
        .bind(card_id)
        .bind(version)
        .fetch_one(&mut *tx)
        .await?;
        if ran.0 > 0 {
            sqlx::query("UPDATE decisions SET skipped = 'some actions already ran: edits not applied' WHERE id = ?")
                .bind(id)
                .execute(&mut *tx)
                .await?;
            return Ok(None);
        }
        sqlx::query("DELETE FROM actions WHERE card_id = ? AND card_version = ?")
            .bind(card_id)
            .bind(version)
            .execute(&mut *tx)
            .await?;
        for (seq, action) in fields.iter().enumerate() {
            sqlx::query(
                "INSERT INTO actions (card_id, card_version, seq, type, payload, status) \
                 VALUES (?, ?, ?, ?, ?, 'pending')",
            )
            .bind(card_id)
            .bind(version)
            .bind(seq as i64)
            .bind(action.action_type().as_str())
            .bind(json(action))
            .execute(&mut *tx)
            .await?;
        }
    }
    let released = sqlx::query(
        "UPDATE actions SET status = 'released', run_by = NULL, error = NULL \
         WHERE card_id = ? AND card_version = ? AND status IN ('pending', 'stopped')",
    )
    .bind(card_id)
    .bind(version)
    .execute(&mut *tx)
    .await?;
    // A lease proposal from before leases moved to Fleetlayer: nothing carries it out any more.
    let leases = sqlx::query(
        "UPDATE actions SET status = 'done', outcome = ? \
         WHERE card_id = ? AND card_version = ? AND type = 'lease' AND status = 'released'",
    )
    .bind(json(&serde_json::json!({ "approved": false, "reason": quietdeck_types::action::LEASES_RETIRED })))
    .bind(card_id)
    .bind(version)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    let watches = crate::pings::apply_released(&mut *tx, card_id, version).await?;
    if released.rows_affected() == leases + watches {
        // Nothing left to run (a sent row he only looked at, a retired lease proposal, a watch): done.
        sqlx::query("UPDATE cards SET state = 'done', updated_at = ? WHERE id = ?")
            .bind(now)
            .bind(card_id)
            .execute(&mut *tx)
            .await?;
        return Ok(None);
    }
    sqlx::query("UPDATE cards SET state = 'approved', handoff_reason = NULL, updated_at = ? WHERE id = ?")
        .bind(now)
        .bind(card_id)
        .execute(&mut *tx)
        .await?;
    Ok(Some((node, tab)))
}

/// A card `rules match` allowed: approved and released at once, with no undo window, to the posting agent's runner
/// or the agent, like any approval. The match is counted on the rule, and its session starts against the cap.
pub async fn release_automatic(
    db: &Db,
    card_id: i64,
    version: i64,
    grant_id: i64,
    session_starts: usize,
) -> anyhow::Result<Waiting> {
    let now = now_ms();
    let mut tx = crate::db::write_tx(db).await?;
    sqlx::query(
        "INSERT INTO decisions (card_id, card_version, kind, release_after, released_at, at) \
         VALUES (?, ?, 'approve', ?, ?, ?)",
    )
    .bind(card_id)
    .bind(version)
    .bind(now)
    .bind(now)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    let released = sqlx::query(
        "UPDATE actions SET status = 'released' WHERE card_id = ? AND card_version = ? AND status = 'pending'",
    )
    .bind(card_id)
    .bind(version)
    .execute(&mut *tx)
    .await?;
    crate::store::rules::record_match(&mut tx, grant_id).await?;
    crate::store::rules::record_session_starts(&mut tx, card_id, session_starts).await?;
    let watches = crate::pings::apply_released(&mut tx, card_id, version).await?;
    let left = released.rows_affected().saturating_sub(watches);
    if left == 0 {
        sqlx::query("UPDATE cards SET state = 'done', updated_at = ? WHERE id = ?")
            .bind(now)
            .bind(card_id)
            .execute(&mut *tx)
            .await?;
    }
    let (node, tab): (String, String) = sqlx::query_as("SELECT posted_node, posted_tab FROM cards WHERE id = ?")
        .bind(card_id)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Waiting { node, tab, decisions: left.min(1) as usize })
}

#[derive(sqlx::FromRow)]
struct DecisionRow {
    id: i64,
    card_id: i64,
    card_version: i64,
    kind: String,
    fields: Option<String>,
    text: Option<String>,
    released_at: Option<i64>,
    claimed_by: Option<String>,
    picked_up_at: Option<i64>,
    handoff_reason: Option<String>,
    at: i64,
}

impl DecisionRow {
    fn into_decision(self) -> anyhow::Result<Decision> {
        Ok(Decision {
            id: self.id,
            card_id: self.card_id,
            card_version: self.card_version,
            kind: parse_enum(&self.kind)?,
            fields: self.fields.as_deref().map(from_json).transpose()?,
            text: self.text,
            released_at: ts_opt(self.released_at),
            claimed_by: self.claimed_by.as_deref().map(parse_enum::<RunBy>).transpose()?,
            picked_up_at: ts_opt(self.picked_up_at),
            at: ts(self.at),
        })
    }
}

/// An approved card that stopped moving, handed to its agent by [`unstick`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stuck {
    pub card_id: i64,
    pub node: String,
    pub tab: String,
    pub reason: String,
}

/// The watchdog: nothing approved may sit in progress. A card the runner claimed more than `claimed_ms` ago and never
/// finished (it stopped mid-batch, or an action never reported back), and a released card nobody took within
/// `unclaimed_ms`, are handed to the agent that posted them with the reason. Nothing that may already have happened
/// is run again by itself: the agent checks and finishes it.
pub async fn unstick(db: &Db, now: i64, claimed_ms: i64, unclaimed_ms: i64) -> anyhow::Result<Vec<Stuck>> {
    type Row = (i64, i64, i64, String, String, Option<String>, Option<i64>, i64);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT d.id, d.card_id, d.card_version, c.posted_node, c.posted_tab, d.claimed_by, d.picked_up_at, \
           d.released_at \
         FROM decisions d JOIN cards c ON c.id = d.card_id \
         WHERE d.released_at IS NOT NULL AND d.skipped IS NULL AND d.handoff_reason IS NULL \
           AND d.kind IN ('approve', 'edit', 'adjust') AND c.version = d.card_version \
           AND c.state IN ('approved', 'executing') \
           AND ((d.claimed_by = 'runner' AND d.picked_up_at < ?) OR (d.claimed_by IS NULL AND d.released_at < ?)) \
           AND EXISTS (SELECT 1 FROM actions a WHERE a.card_id = d.card_id AND a.card_version = d.card_version \
             AND a.status IN ('released', 'started'))",
    )
    .bind(now - claimed_ms)
    .bind(now - unclaimed_ms)
    .fetch_all(db)
    .await?;
    let mut out = Vec::new();
    for (id, card_id, version, node, tab, claimed_by, picked_up_at, released_at) in rows {
        let kinds: Vec<(String,)> = sqlx::query_as(
            "SELECT type FROM actions WHERE card_id = ? AND card_version = ? AND status = 'started' ORDER BY seq",
        )
        .bind(card_id)
        .bind(version)
        .fetch_all(db)
        .await?;
        let kinds: Vec<String> = kinds.into_iter().map(|(t,)| t.replace('_', " ")).collect();
        let minutes = (now - picked_up_at.unwrap_or(released_at)) / 60_000;
        let reason = match (claimed_by.as_deref(), kinds.is_empty()) {
            (Some(_), false) => format!(
                "stuck in progress for {minutes} minutes: the runner started its {} and never reported back. Check \
                 whether it happened, then finish it",
                kinds.join(" and ")
            ),
            (Some(_), true) => format!(
                "stuck for {minutes} minutes: the runner claimed it and never started it (it may have restarted). \
                 Carry it out"
            ),
            (None, _) => {
                format!("approved {minutes} minutes ago and nothing took it (is the runner running?). Carry it out")
            }
        };
        let mut tx = crate::db::write_tx(db).await?;
        sqlx::query("UPDATE decisions SET claimed_by = NULL, picked_up_at = NULL, handoff_reason = ? WHERE id = ?")
            .bind(&reason)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "UPDATE actions SET status = 'released', run_by = NULL, started_at = NULL \
             WHERE card_id = ? AND card_version = ? AND status IN ('released', 'started')",
        )
        .bind(card_id)
        .bind(version)
        .execute(&mut *tx)
        .await?;
        sqlx::query("UPDATE cards SET state = 'handed_off', handoff_reason = ?, updated_at = ? WHERE id = ?")
            .bind(&reason)
            .bind(now)
            .bind(card_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        out.push(Stuck { card_id, node, tab, reason });
    }
    Ok(out)
}

/// `quietdeck decisions take`: every released decision on cards this agent posted, claimed for it in one go.
pub async fn take(db: &Db, me: &SessionRef) -> anyhow::Result<Vec<Released>> {
    let now = now_ms();
    let rows: Vec<DecisionRow> = sqlx::query_as(
        "SELECT d.id, d.card_id, d.card_version, d.kind, d.fields, d.text, d.released_at, d.claimed_by, \
           d.picked_up_at, d.handoff_reason, d.at \
         FROM decisions d JOIN cards c ON c.id = d.card_id \
         WHERE d.released_at IS NOT NULL AND d.claimed_by IS NULL AND d.skipped IS NULL \
           AND d.kind IN ('approve', 'edit', 'adjust') AND c.version = d.card_version \
           AND c.posted_node = ? AND c.posted_tab = ? \
         ORDER BY d.id",
    )
    .bind(&me.node)
    .bind(&me.tab)
    .fetch_all(db)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let claimed = sqlx::query(
            "UPDATE decisions SET claimed_by = 'agent', picked_up_at = ? WHERE id = ? AND claimed_by IS NULL",
        )
        .bind(now)
        .bind(row.id)
        .execute(db)
        .await?;
        if claimed.rows_affected() == 0 {
            continue;
        }
        sqlx::query(
            "UPDATE actions SET run_by = 'agent' WHERE card_id = ? AND card_version = ? AND status = 'released'",
        )
        .bind(row.card_id)
        .bind(row.card_version)
        .execute(db)
        .await?;
        let card =
            cards::get(db, row.card_id).await?.ok_or_else(|| anyhow::anyhow!("card {} vanished", row.card_id))?;
        let handoff_reason = row.handoff_reason.clone();
        let mut decision = row.into_decision()?;
        decision.claimed_by = Some(RunBy::Agent);
        decision.picked_up_at = Some(ts(now));
        let changes = crate::reports::changes_for_card(db, card.id).await?;
        out.push(Released { actions: card.action_records.clone(), decision, card, handoff_reason, changes });
    }
    Ok(out)
}

/// The runner's `runner_take`: every released decision on its agent's cards that nobody has claimed and it hasn't
/// handed over. Nothing is claimed until [`runner_sort`].
pub async fn runner_take(db: &Db, agent: &SessionRef) -> anyhow::Result<Vec<Released>> {
    let rows: Vec<DecisionRow> = sqlx::query_as(
        "SELECT d.id, d.card_id, d.card_version, d.kind, d.fields, d.text, d.released_at, d.claimed_by, \
           d.picked_up_at, d.handoff_reason, d.at \
         FROM decisions d JOIN cards c ON c.id = d.card_id \
         WHERE d.released_at IS NOT NULL AND d.claimed_by IS NULL AND d.skipped IS NULL AND d.handoff_reason IS NULL \
           AND d.kind IN ('approve', 'edit', 'adjust') AND c.version = d.card_version \
           AND c.posted_node = ? AND c.posted_tab = ? \
         ORDER BY d.id",
    )
    .bind(&agent.node)
    .bind(&agent.tab)
    .fetch_all(db)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let card =
            cards::get(db, row.card_id).await?.ok_or_else(|| anyhow::anyhow!("card {} vanished", row.card_id))?;
        let decision = row.into_decision()?;
        let changes = crate::reports::changes_for_card(db, card.id).await?;
        out.push(Released { actions: card.action_records.clone(), decision, card, handoff_reason: None, changes });
    }
    Ok(out)
}

/// The runner's sorting: claim the decisions it carries out, and hand the rest to the agent with their reasons.
/// Returns the decisions it now holds; one the agent took in the meantime isn't among them. A hand-off for lack of a
/// handler adds one to that action type's count for this node, and nothing else is recorded about it.
pub async fn runner_sort(
    db: &Db,
    agent: &SessionRef,
    claims: &[i64],
    handoffs: &[quietdeck_types::node::Handoff],
) -> anyhow::Result<Vec<i64>> {
    let now = now_ms();
    let mut held = Vec::new();
    let mut touched = Vec::new();
    let mut tx = crate::db::write_tx(db).await?;
    let mine = |id: i64| {
        sqlx::query_as::<_, (i64, i64)>(
            "SELECT d.card_id, d.card_version FROM decisions d JOIN cards c ON c.id = d.card_id \
             WHERE d.id = ? AND d.claimed_by IS NULL AND d.handoff_reason IS NULL AND d.released_at IS NOT NULL \
               AND d.skipped IS NULL AND c.version = d.card_version AND c.posted_node = ? AND c.posted_tab = ?",
        )
        .bind(id)
        .bind(agent.node.clone())
        .bind(agent.tab.clone())
    };
    for &id in claims {
        let Some((card_id, version)) = mine(id).fetch_optional(&mut *tx).await? else { continue };
        sqlx::query("UPDATE decisions SET claimed_by = 'runner', picked_up_at = ? WHERE id = ?")
            .bind(now)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "UPDATE actions SET run_by = 'runner' WHERE card_id = ? AND card_version = ? AND status = 'released'",
        )
        .bind(card_id)
        .bind(version)
        .execute(&mut *tx)
        .await?;
        held.push(id);
        touched.push(card_id);
    }
    for h in handoffs {
        let Some((card_id, _)) = mine(h.decision_id).fetch_optional(&mut *tx).await? else { continue };
        sqlx::query("UPDATE decisions SET handoff_reason = ? WHERE id = ?")
            .bind(&h.reason)
            .bind(h.decision_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "UPDATE cards SET state = 'handed_off', handoff_reason = ?, updated_at = ? \
             WHERE id = ? AND state IN ('approved', 'revising')",
        )
        .bind(&h.reason)
        .bind(now)
        .bind(card_id)
        .execute(&mut *tx)
        .await?;
        if let Some(t) = h.no_handler {
            sqlx::query(
                "INSERT INTO runner_handoff_stats (node, action_type, count, last_at) VALUES (?, ?, 1, ?3) \
                 ON CONFLICT (node, action_type) DO UPDATE SET count = count + 1, last_at = ?3",
            )
            .bind(&agent.node)
            .bind(t.as_str())
            .bind(now)
            .execute(&mut *tx)
            .await?;
        }
    }
    tx.commit().await?;
    for id in touched {
        cards::refresh_state(db, id).await?;
    }
    Ok(held)
}

/// The action, checked as one this agent may run: on a card it posted, at the card's current version.
async fn own_action(db: &Db, me: &SessionRef, action_id: i64) -> Result<(ActionRecord, Card), AppError> {
    let card_id: Option<(i64,)> =
        sqlx::query_as("SELECT card_id FROM actions WHERE id = ?").bind(action_id).fetch_optional(db).await?;
    let Some((card_id,)) = card_id else { return Err(AppError::NotFound(format!("no action {action_id}"))) };
    let card = cards::get(db, card_id).await?.ok_or_else(|| AppError::NotFound(format!("no card {card_id}")))?;
    if card.posted_by.node != me.node || card.posted_by.tab != me.tab {
        return Err(AppError::Forbidden(format!(
            "action {action_id} is on a card {} posted; only that session runs it",
            card.posted_by.address()
        )));
    }
    let Some(action) = card.action_records.iter().find(|a| a.id == action_id).cloned() else {
        return Err(AppError::Conflict(format!(
            "action {action_id} belongs to an older version of card {card_id}: take the card again"
        )));
    };
    Ok((action, card))
}

/// `quietdeck action start` (and the runner's): claim an action just before running it. Refused once Stop has been
/// pressed, and for an action the other side (runner or agent) claimed.
pub async fn start(db: &Db, me: &SessionRef, who: RunBy, action_id: i64) -> Result<ActionRecord, AppError> {
    let (action, card) = own_action(db, me, action_id).await?;
    if let Some(owner) = action.run_by
        && owner != who
    {
        return Err(AppError::Conflict(format!(
            "action {action_id} is the {}'s to run, not the {}'s",
            enum_str(&owner),
            enum_str(&who)
        )));
    }
    if who == RunBy::Runner && action.run_by.is_none() && action.status == ActionStatus::Released {
        return Err(AppError::Conflict(format!("action {action_id} isn't claimed by the runner")));
    }
    let now = now_ms();
    let res = sqlx::query(
        "UPDATE actions SET status = 'started', started_at = ?, run_by = ? \
         WHERE id = ? AND status = 'released' AND (run_by IS NULL OR run_by = ?)",
    )
    .bind(now)
    .bind(enum_str(&who))
    .bind(action_id)
    .bind(enum_str(&who))
    .execute(db)
    .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::Conflict(match action.status {
            ActionStatus::Stopped => format!("action {action_id} was stopped: don't run it"),
            ActionStatus::Pending => format!("action {action_id} isn't approved"),
            ActionStatus::Started => format!("action {action_id} has already started"),
            ActionStatus::Done | ActionStatus::Failed => format!("action {action_id} has already finished"),
            ActionStatus::Released => format!("action {action_id} changed while starting: try again"),
        }));
    }
    cards::refresh_state(db, card.id).await?;
    let updated = cards::actions_for(db, card.id, card.version).await?;
    Ok(updated.into_iter().find(|a| a.id == action_id).ok_or_else(|| anyhow::anyhow!("action {action_id} vanished"))?)
}

/// `quietdeck actions report` (and `action done|fail`): every result in one call. Each is checked on its own.
pub async fn report(
    db: &Db,
    me: &SessionRef,
    who: RunBy,
    reports: &[ActionReport],
) -> Result<Vec<ReportReceipt>, AppError> {
    let now = now_ms();
    let mut out = Vec::with_capacity(reports.len());
    let mut touched = Vec::new();
    for r in reports {
        let result = async {
            garde::Validate::validate(r).map_err(|e| AppError::BadRequest(e.to_string()))?;
            let (action, card) = own_action(db, me, r.action_id).await?;
            if action.run_by.is_some_and(|owner| owner != who) {
                return Err(AppError::Conflict(format!(
                    "action {} was started by the {}: only it reports the result",
                    r.action_id,
                    enum_str(&action.run_by.unwrap_or(who))
                )));
            }
            if action.status != ActionStatus::Started {
                return Err(AppError::Conflict(format!(
                    "action {} is {}, not started: run `quietdeck action start {}` before carrying it out",
                    r.action_id,
                    enum_str(&action.status),
                    r.action_id
                )));
            }
            let (status, outcome, error) = match &r.result {
                ActionResult::Done { outcome } => ("done", outcome.as_ref().map(json), None),
                ActionResult::Failed { error } => ("failed", None, Some(error.clone())),
            };
            sqlx::query(
                "UPDATE actions SET status = ?, outcome = ?, error = ?, finished_at = ? WHERE id = ? AND status = 'started'",
            )
            .bind(status)
            .bind(outcome)
            .bind(error)
            .bind(now)
            .bind(r.action_id)
            .execute(db)
            .await?;
            Ok::<i64, AppError>(card.id)
        }
        .await;
        match result {
            Ok(card_id) => {
                touched.push(card_id);
                out.push(ReportReceipt { action_id: r.action_id, error: None });
            }
            Err(e) => out.push(ReportReceipt { action_id: r.action_id, error: Some(e.to_string()) }),
        }
    }
    touched.sort_unstable();
    touched.dedup();
    for id in touched {
        cards::refresh_state(db, id).await?;
    }
    Ok(out)
}

/// Stop: cancel every batch still in its undo window, and stop every approved action that hasn't started. Their cards
/// go back to Actions for another try.
pub async fn stop(db: &Db) -> anyhow::Result<StopResult> {
    let mut tx = crate::db::write_tx(db).await?;
    let decisions: (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM decisions WHERE batch IN (SELECT id FROM decision_batches WHERE released_at IS NULL)",
    )
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM decision_batches WHERE released_at IS NULL").execute(&mut *tx).await?;
    let cards_hit: Vec<(i64,)> =
        sqlx::query_as("SELECT DISTINCT card_id FROM actions WHERE status = 'released'").fetch_all(&mut *tx).await?;
    let actions =
        sqlx::query("UPDATE actions SET status = 'stopped' WHERE status = 'released'").execute(&mut *tx).await?;
    tx.commit().await?;
    for (id,) in cards_hit {
        cards::refresh_state(db, id).await?;
    }
    Ok(StopResult { actions: actions.rows_affected() as i64, decisions: decisions.0 })
}

/// Retry a card whose action failed: its failed actions are approved again, released at once.
pub async fn retry(db: &Db, card_id: i64) -> Result<Approving, AppError> {
    let card = cards::get(db, card_id).await?.ok_or_else(|| AppError::NotFound(format!("no card {card_id}")))?;
    if card.state != CardState::Failed {
        return Err(AppError::Conflict(format!("card {card_id} is {}, not failed", enum_str(&card.state))));
    }
    sqlx::query(
        "UPDATE actions SET status = 'pending', error = NULL, started_at = NULL, finished_at = NULL \
         WHERE card_id = ? AND card_version = ? AND status = 'failed'",
    )
    .bind(card_id)
    .bind(card.version)
    .execute(db)
    .await?;
    sqlx::query("UPDATE cards SET state = 'open', updated_at = ? WHERE id = ?")
        .bind(now_ms())
        .bind(card_id)
        .execute(db)
        .await?;
    let req = ApproveAll {
        cards: vec![CardDecision {
            card_id,
            version: card.version,
            kind: DecisionKind::Approve,
            fields: None,
            text: None,
        }],
        timeline: vec![],
        single: Some(true),
        // Retry is pressed on the card itself.
        on_screen: Some(vec![card_id]),
    };
    approve_all(db, &req, 0).await
}

/// A card's own decision: Leave for later, Move up or Move down. They take effect at once.
pub async fn decide(db: &Db, card_id: i64, d: &Decide) -> Result<Card, AppError> {
    garde::Validate::validate(d).map_err(|e| AppError::BadRequest(e.to_string()))?;
    let card = cards::get(db, card_id).await?.ok_or_else(|| AppError::NotFound(format!("no card {card_id}")))?;
    if card.version != d.version {
        return Err(AppError::Conflict(format!("card {card_id} has a newer version ({})", card.version)));
    }
    if card.state.is_finished() || matches!(card.state, CardState::Approved | CardState::Executing) {
        return Err(AppError::Conflict(format!("card {card_id} is {}", enum_str(&card.state))));
    }
    let now = now_ms();
    let mut tx = crate::db::write_tx(db).await?;
    match d.kind {
        DecisionKind::Later => {
            sqlx::query(
                "INSERT INTO later (account, thread_key, left_at, last_message_ref) VALUES (?, ?, ?, ?) \
                 ON CONFLICT (owner_type, owner_id, account, thread_key) \
                 DO UPDATE SET left_at = excluded.left_at, last_message_ref = excluded.last_message_ref",
            )
            .bind(&card.input.account)
            .bind(&card.input.thread_key)
            .bind(now)
            .bind(&card.input.last_message_ref)
            .execute(&mut *tx)
            .await?;
            sqlx::query("UPDATE cards SET state = 'later', updated_at = ? WHERE id = ?")
                .bind(now)
                .bind(card_id)
                .execute(&mut *tx)
                .await?;
            sqlx::query(
                "UPDATE actions SET status = 'stopped' WHERE card_id = ? AND status IN ('pending', 'released')",
            )
            .bind(card_id)
            .execute(&mut *tx)
            .await?;
        }
        DecisionKind::MoveUp if card.state == CardState::Later => {
            // Bring a thread back from the Later list: its card returns to Actions as it was.
            sqlx::query("DELETE FROM later WHERE account = ? AND thread_key = ?")
                .bind(&card.input.account)
                .bind(&card.input.thread_key)
                .execute(&mut *tx)
                .await?;
            sqlx::query("UPDATE cards SET state = 'open', section = 'actions', updated_at = ? WHERE id = ?")
                .bind(now)
                .bind(card_id)
                .execute(&mut *tx)
                .await?;
            sqlx::query(
                "UPDATE actions SET status = 'pending' WHERE card_id = ? AND card_version = ? AND status = 'stopped'",
            )
            .bind(card_id)
            .bind(card.version)
            .execute(&mut *tx)
            .await?;
        }
        DecisionKind::MoveUp | DecisionKind::MoveDown => {
            let section = if d.kind == DecisionKind::MoveUp { CardSection::Actions } else { CardSection::ArchiveList };
            sqlx::query("UPDATE cards SET section = ?, updated_at = ? WHERE id = ?")
                .bind(enum_str(&section))
                .bind(now)
                .bind(card_id)
                .execute(&mut *tx)
                .await?;
        }
        other => {
            return Err(AppError::BadRequest(format!(
                "{} goes through Approve All (POST /api/v1/decisions/approve-all, with single: true for one card)",
                enum_str(&other)
            )));
        }
    }
    // Kept for the learning loop, already released and never taken.
    sqlx::query("INSERT INTO decisions (card_id, card_version, kind, text, released_at, at) VALUES (?, ?, ?, ?, ?, ?)")
        .bind(card_id)
        .bind(card.version)
        .bind(enum_str(&d.kind))
        .bind(&d.text)
        .bind(now)
        .bind(now)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(cards::get(db, card_id).await?.ok_or_else(|| anyhow::anyhow!("card {card_id} vanished"))?)
}

/// The batch still in its undo window, for the Inbox's bar after a reload.
pub async fn approving(db: &Db) -> anyhow::Result<Option<Approving>> {
    let row: Option<(String, i64)> = sqlx::query_as(
        "SELECT id, release_after FROM decision_batches WHERE released_at IS NULL ORDER BY created_at DESC LIMIT 1",
    )
    .fetch_optional(db)
    .await?;
    let Some((batch, release_after)) = row else { return Ok(None) };
    let cards: Vec<(i64,)> =
        sqlx::query_as("SELECT card_id FROM decisions WHERE batch = ? ORDER BY id").bind(&batch).fetch_all(db).await?;
    Ok(Some(Approving {
        batch,
        release_at: ts(release_after),
        cards: cards.into_iter().map(|r| r.0).collect(),
        skipped: vec![],
    }))
}

/// Whether any approved action is still waiting or running.
pub async fn running(db: &Db) -> anyhow::Result<bool> {
    let row: Option<(i64,)> = sqlx::query_as("SELECT 1 FROM actions WHERE status IN ('released', 'started') LIMIT 1")
        .fetch_optional(db)
        .await?;
    Ok(row.is_some())
}

/// When an agent last posted a card or took decisions.
pub async fn last_agent_at(db: &Db) -> anyhow::Result<Option<i64>> {
    let row: (Option<i64>,) = sqlx::query_as(
        "SELECT MAX(t) FROM (SELECT MAX(prepared_at) AS t FROM cards UNION ALL SELECT MAX(picked_up_at) FROM decisions)",
    )
    .fetch_one(db)
    .await?;
    Ok(row.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use quietdeck_types::card::CardInput;
    use serde_json::json;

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
        let a = approve_all(
            &db,
            &ApproveAll { cards: vec![approve(&c)], timeline: vec![], single: None, on_screen: None },
            60,
        )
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
        let a =
            approve_all_settling(&db, &req, 60, Settle { on_screen_ms: 10_000, off_screen_ms: 10_000 }).await.unwrap();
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
        sqlx::query("INSERT INTO reports (markdown, posted_node, posted_tab, created_at, updated_at) VALUES ('x', 'n', 't', 0, 0)")
            .execute(&db)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO report_changes (report_id, version, summary, cards, at) VALUES (1, 2, 'Changed', ?, ?)",
        )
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
        approve_all(
            &db,
            &ApproveAll { cards: vec![approve(&v1)], timeline: vec![], single: None, on_screen: None },
            60,
        )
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
        let a = approve_all(
            &db,
            &ApproveAll { cards: vec![approve(&v1)], timeline: vec![], single: None, on_screen: None },
            0,
        )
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
        approve_all(&db, &ApproveAll { cards: vec![d], timeline: vec![], single: None, on_screen: None }, 0)
            .await
            .unwrap();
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
        approve_all(&db, &ApproveAll { cards: vec![d], timeline: vec![], single: None, on_screen: None }, 0)
            .await
            .unwrap();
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
            &ApproveAll {
                cards: vec![approve(&empty), approve(&later)],
                timeline: vec![],
                single: None,
                on_screen: None,
            },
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
        let read: (Option<i64>,) = sqlx::query_as("SELECT read_at FROM timeline_entries WHERE id = ?")
            .bind(e.id)
            .fetch_one(&db)
            .await
            .unwrap();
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
}
