//! The Status board: each agent's own row (`quietdeck status`: its main task, 0–100%, its story and pull request), and
//! the check-ins that keep it current.
//!
//! An agent sets its row when its task or stage changes. Every minute the deck notes each running session's last real
//! work: a turn counts unless it started within two minutes of a check-in, so answering one never makes a session look
//! busy. A session that's working, or worked within `status.every_minutes`, whose row is older than that and that
//! wasn't checked in with in that time, gets one message asking it to update its row (or confirm it with `--same`).
//! Never one that's blocked on a prompt, while the person is away or asleep, or in a tab on `status.skip_tabs` (which
//! also leaves the board). Never one whose row is an ongoing role: it has no progress to move, and the session changes
//! the row itself when its role changes. Nor one that cleared its row (`--clear`, nothing on), until the person starts
//! a turn there or [`CLEARED_QUIET_MS`] passes.

use std::time::Duration;

use quietdeck_types::SessionRef;
use quietdeck_types::board::{Board, BoardGroup, BoardRow, BoardSet, STAGES};

use crate::db::{Db, now_ms};
use crate::error::{AppError, AppResult};
use crate::state::AppState;

const MINUTE: i64 = 60_000;
/// A turn that starts this soon after a check-in is the answer to it, not new work.
const REPLY_WITHIN_MS: i64 = 2 * MINUTE;

/// SQL: the session `s` (a `sessions` row) is answering a check-in, its current status having started within two
/// minutes after one. The overseer's watch doesn't count such a turn as new work (`overseer_told.worked`), so a round of
/// check-ins doesn't make every session's next idle news.
pub const ANSWERING_CHECKIN: &str = "EXISTS (SELECT 1 FROM board_watch w WHERE w.node = s.node \
     AND w.session_id = s.session_id AND w.checkin_at IS NOT NULL AND s.status_changed_at >= w.checkin_at \
     AND s.status_changed_at - w.checkin_at <= 120000)";
/// SQL: the session `s` may be answering a check-in that reached it late (queued while it worked, or through a slow
/// node): its current status started within [`LATE_CHECKIN_MS`] after one it hadn't answered on the board yet, or
/// within the two minutes of [`ANSWERING_CHECKIN`]. Only for "started working again" when Fleetlayer has no word on
/// what began the turn; never for the worked marking, where it would hide the person's real work after a check-in.
pub const ANSWERING_CHECKIN_LATE: &str = "EXISTS (SELECT 1 FROM board_watch w WHERE w.node = s.node \
     AND w.session_id = s.session_id AND w.checkin_at IS NOT NULL AND s.status_changed_at >= w.checkin_at \
     AND (s.status_changed_at - w.checkin_at <= 120000 OR (s.status_changed_at - w.checkin_at <= 1800000 \
          AND NOT EXISTS (SELECT 1 FROM board_rows r WHERE r.node = w.node AND r.session_id = w.session_id \
               AND r.updated_at >= w.checkin_at AND r.updated_at <= s.status_changed_at))))";
/// How long after a check-in a turn may still answer it, while the session hasn't updated its row since. Keep in step
/// with the 1800000 in [`ANSWERING_CHECKIN_LATE`].
pub const LATE_CHECKIN_MS: i64 = 30 * MINUTE;
/// After `quietdeck status --clear`, how long the session is left alone when the person hasn't started a turn there.
pub const CLEARED_QUIET_MS: i64 = 4 * 60 * MINUTE;
/// A row at 100% stays on the board this long after.
const SHIPPED_FOR_MS: i64 = 2 * 60 * MINUTE;
const TICK: Duration = Duration::from_secs(60);
const TITLE_MAX: usize = 120;

/// The caller's running session: its own ID, else the session running in its tab.
async fn session_of(db: &Db, me: &SessionRef) -> AppResult<String> {
    if let Some(id) = &me.session_id {
        let known: Option<(i64,)> = sqlx::query_as("SELECT 1 FROM sessions WHERE node = ? AND session_id = ?")
            .bind(&me.node)
            .bind(id)
            .fetch_optional(db)
            .await?;
        if known.is_some() {
            return Ok(id.clone());
        }
    }
    crate::store::sessions::running_in_tab(db, &me.node, &me.tab).await?.ok_or_else(|| {
        AppError::BadRequest(format!(
            "the deck doesn't know a session running in {}@{}: run this from an agent's session",
            me.tab, me.node
        ))
    })
}

/// `sc-1234`, `1234` or a story URL → (`sc-1234`, its link when the workspace is known or the URL was given).
pub fn story_link(input: &str, workspace: Option<&str>) -> Result<(String, Option<String>), String> {
    let s = input.trim();
    if s.starts_with("https://") {
        let n = s
            .split("/story/")
            .nth(1)
            .and_then(|rest| rest.split(['/', '?', '#']).next())
            .filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
            .ok_or_else(|| format!("{s} isn't a Shortcut story's link (…/story/1234)"))?;
        return Ok((format!("sc-{n}"), Some(s.to_string())));
    }
    let n = s.strip_prefix("sc-").or_else(|| s.strip_prefix("SC-")).unwrap_or(s);
    if n.is_empty() || !n.chars().all(|c| c.is_ascii_digit()) {
        return Err(format!("{s} isn't a story: give sc-1234, 1234 or the story's link"));
    }
    Ok((format!("sc-{n}"), workspace.map(|w| format!("https://app.shortcut.com/{w}/story/{n}"))))
}

/// `owner/repo#12`, a pull request's URL, or `#12` → (shown as, its link when the repository is known).
pub fn pr_link(input: &str) -> Result<(String, Option<String>), String> {
    let s = input.trim();
    if let Some(rest) = s.strip_prefix("https://github.com/") {
        let parts: Vec<&str> = rest.split(['/', '?', '#']).collect();
        if let [owner, repo, "pull", n, ..] = parts.as_slice()
            && !n.is_empty()
            && n.chars().all(|c| c.is_ascii_digit())
        {
            return Ok((format!("{owner}/{repo}#{n}"), Some(format!("https://github.com/{owner}/{repo}/pull/{n}"))));
        }
        return Err(format!("{s} isn't a pull request's link (github.com/owner/repo/pull/12)"));
    }
    let (repo, n) = match s.rsplit_once('#') {
        Some((repo, n)) => (repo, n),
        None => ("", s),
    };
    if n.is_empty() || !n.chars().all(|c| c.is_ascii_digit()) {
        return Err(format!("{s} isn't a pull request: give owner/repo#12, #12 or its link"));
    }
    let repo_ok = repo.split('/').count() == 2
        && repo.split('/').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)));
    if repo_ok {
        Ok((format!("{repo}#{n}"), Some(format!("https://github.com/{repo}/pull/{n}"))))
    } else if repo.is_empty() {
        Ok((format!("#{n}"), None))
    } else {
        Err(format!("{s} isn't a pull request: give owner/repo#12, #12 or its link"))
    }
}

/// Keeps the row as it is now, with what made it so.
async fn history(db: &Db, node: &str, session: &str, source: &str, now: i64) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO board_history (node, session_id, title, progress, ongoing, story, pr, source, at) \
         SELECT node, session_id, title, progress, ongoing, story, pr, ?, ? FROM board_rows \
         WHERE node = ? AND session_id = ?",
    )
    .bind(source)
    .bind(now)
    .bind(node)
    .bind(session)
    .execute(db)
    .await?;
    Ok(())
}

type StoredRow = (Option<String>, Option<i64>, i64, Option<String>, Option<String>, Option<String>, Option<String>);

/// `quietdeck status`: sets the caller's row.
pub async fn set(state: &AppState, me: &SessionRef, req: &BoardSet) -> AppResult<()> {
    let db = &state.db;
    let session = session_of(db, me).await?;
    let now = now_ms();
    let watch: Option<(Option<i64>,)> =
        sqlx::query_as("SELECT checkin_at FROM board_watch WHERE node = ? AND session_id = ?")
            .bind(&me.node)
            .bind(&session)
            .fetch_optional(db)
            .await?;
    let after_checkin = watch.and_then(|w| w.0).is_some_and(|at| now - at <= 10 * MINUTE);
    if req.clear {
        history(db, &me.node, &session, "clear", now).await?;
        sqlx::query("DELETE FROM board_rows WHERE node = ? AND session_id = ?")
            .bind(&me.node)
            .bind(&session)
            .execute(db)
            .await?;
        state.changed(crate::events::Changed::Sessions);
        return Ok(());
    }
    let old: Option<StoredRow> = sqlx::query_as(
        "SELECT title, progress, ongoing, story, story_url, pr, pr_url FROM board_rows WHERE node = ? AND session_id = ?",
    )
    .bind(&me.node)
    .bind(&session)
    .fetch_optional(db)
    .await?;
    if req.same && req.title.is_none() && req.progress.is_none() && req.story.is_none() && req.pr.is_none() {
        if old.is_none() {
            return Err(AppError::BadRequest(
                "you have no row yet: set one with `quietdeck status \"<short title>\" --progress <0-100>`".into(),
            ));
        }
        sqlx::query("UPDATE board_rows SET updated_at = ? WHERE node = ? AND session_id = ?")
            .bind(now)
            .bind(&me.node)
            .bind(&session)
            .execute(db)
            .await?;
        history(db, &me.node, &session, "same", now).await?;
        state.changed(crate::events::Changed::Sessions);
        return Ok(());
    }
    let (mut title, mut progress, mut ongoing, mut story, mut story_url, mut pr, mut pr_url) =
        old.clone().unwrap_or((None, None, 0, None, None, None, None));
    if let Some(t) = &req.title {
        let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
        if t.is_empty() {
            return Err(AppError::BadRequest("the title is empty".into()));
        }
        if t.chars().count() > TITLE_MAX {
            return Err(AppError::BadRequest(format!("keep the title under {TITLE_MAX} characters")));
        }
        title = Some(t);
    }
    if let Some(p) = req.progress {
        if p > 100 {
            return Err(AppError::BadRequest(format!("progress is 0-100 ({STAGES})")));
        }
        progress = Some(p as i64);
    }
    if let Some(o) = req.ongoing {
        ongoing = o as i64;
        // An ongoing role has no progress: a percentage kept from before would only come back in the check-ins.
        if o && req.progress.is_none() {
            progress = None;
        }
    }
    if let Some(s) = &req.story {
        (story, story_url) = if s.trim().is_empty() {
            (None, None)
        } else {
            let (st, url) =
                story_link(s, state.config.status.shortcut_workspace.as_deref()).map_err(AppError::BadRequest)?;
            (Some(st), url)
        };
    }
    if let Some(p) = &req.pr {
        (pr, pr_url) = if p.trim().is_empty() {
            (None, None)
        } else {
            let (shown, url) = pr_link(p).map_err(AppError::BadRequest)?;
            (Some(shown), url)
        };
    }
    if title.is_none() {
        return Err(AppError::BadRequest(
            "give your main task's title: `quietdeck status \"<short title>\" --progress <0-100>`".into(),
        ));
    }
    let done_now = progress == Some(100) && ongoing == 0;
    sqlx::query(
        "INSERT INTO board_rows (node, session_id, title, progress, ongoing, story, story_url, pr, pr_url, updated_at, \
           done_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
         ON CONFLICT (node, session_id) DO UPDATE SET title = excluded.title, progress = excluded.progress, \
           ongoing = excluded.ongoing, story = excluded.story, story_url = excluded.story_url, pr = excluded.pr, \
           pr_url = excluded.pr_url, updated_at = excluded.updated_at, \
           done_at = CASE WHEN excluded.done_at IS NULL THEN NULL ELSE COALESCE(board_rows.done_at, excluded.done_at) END",
    )
    .bind(&me.node)
    .bind(&session)
    .bind(&title)
    .bind(progress)
    .bind(ongoing)
    .bind(&story)
    .bind(&story_url)
    .bind(&pr)
    .bind(&pr_url)
    .bind(now)
    .bind(done_now.then_some(now))
    .execute(db)
    .await?;
    history(db, &me.node, &session, if after_checkin { "checkin" } else { "self" }, now).await?;
    state.changed(crate::events::Changed::Sessions);
    Ok(())
}

type SessionLine = (String, String, Option<String>, String, i64, Option<String>);
type BoardLine = (
    String,
    String,
    Option<String>,
    Option<i64>,
    i64,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    i64,
    Option<i64>,
);

fn ts(ms: i64) -> jiff::Timestamp {
    jiff::Timestamp::from_millisecond(ms).unwrap_or(jiff::Timestamp::UNIX_EPOCH)
}

/// Where a session sits, or None when it's off the board.
pub fn group(
    status: &str,
    status_since: i64,
    last_work_at: Option<i64>,
    done_at: Option<i64>,
    window_ms: i64,
    now: i64,
) -> Option<BoardGroup> {
    match status {
        "blocked" => Some(BoardGroup::Waiting),
        "working" => Some(BoardGroup::Working),
        _ => {
            let worked = last_work_at.unwrap_or(status_since);
            let recent = now - worked < window_ms;
            let shipped = done_at.is_some_and(|d| now - d < SHIPPED_FOR_MS);
            (recent || shipped).then_some(BoardGroup::Idle)
        }
    }
}

/// The fleet's sessions, read at most every half minute (the board reloads every minute and on every change). None
/// without Fleetlayer, or when it can't be read: then the deck's own table decides alone.
pub async fn live(state: &AppState) -> Option<std::sync::Arc<crate::fleet_sessions::Live>> {
    type Cached = Option<(std::time::Instant, std::sync::Arc<crate::fleet_sessions::Live>)>;
    static CACHE: std::sync::Mutex<Cached> = std::sync::Mutex::new(None);
    if let Some((at, live)) = CACHE.lock().expect("live lock").as_ref()
        && at.elapsed() < Duration::from_secs(30)
    {
        return Some(live.clone());
    }
    let client = state.fleetlayer.as_ref()?;
    match client.fleet().await {
        Ok(fleet) => {
            let live = std::sync::Arc::new(crate::fleet_sessions::Live::of(&fleet));
            *CACHE.lock().expect("live lock") = Some((std::time::Instant::now(), live.clone()));
            Some(live)
        }
        Err(e) => {
            tracing::debug!(error = %e, "the status board can't read the fleet");
            None
        }
    }
}

/// `GET /board`: the rows of running sessions on the board.
pub async fn board(state: &AppState) -> AppResult<Board> {
    let db = &state.db;
    let now = now_ms();
    let window = state.config.status.every_minutes as i64 * MINUTE;
    let sessions: Vec<SessionLine> = sqlx::query_as(
        "SELECT node, session_id, tab, status, status_changed_at, sentence FROM sessions \
         WHERE running = 1 AND closed_at IS NULL",
    )
    .fetch_all(db)
    .await?;
    let rows: Vec<BoardLine> = sqlx::query_as(
        "SELECT node, session_id, title, progress, ongoing, story, story_url, pr, pr_url, updated_at, done_at \
         FROM board_rows",
    )
    .fetch_all(db)
    .await?;
    let watch: Vec<(String, String, Option<i64>, Option<i64>)> =
        sqlx::query_as("SELECT node, session_id, last_work_at, checkin_at FROM board_watch").fetch_all(db).await?;
    let live = live(state).await;
    let mut out = vec![];
    for (node, session_id, tab, status, since, sentence) in sessions {
        // A session the fleet no longer lists has gone, though its close never reached the deck.
        if live.as_ref().is_some_and(|l| !l.keeps(&node, &session_id)) {
            continue;
        }
        // Not real work (a test rig at a prompt on purpose): no row, so no "waiting on you".
        if tab.as_deref().is_some_and(|t| state.config.status.skips(t)) {
            continue;
        }
        let row = rows.iter().find(|r| r.0 == node && r.1 == session_id);
        let w = watch.iter().find(|w| w.0 == node && w.1 == session_id);
        let last_work = w.and_then(|w| w.2);
        let Some(g) = group(&status, since, last_work, row.and_then(|r| r.10), window, now) else { continue };
        out.push(BoardRow {
            node: node.clone(),
            session_id: session_id.clone(),
            tab,
            group: g,
            title: row.and_then(|r| r.2.clone()),
            progress: row.and_then(|r| r.3).map(|p| p.clamp(0, 100) as u8),
            ongoing: row.is_some_and(|r| r.4 != 0),
            story: row.and_then(|r| r.5.clone()),
            story_url: row.and_then(|r| r.6.clone()),
            pr: row.and_then(|r| r.7.clone()),
            pr_url: row.and_then(|r| r.8.clone()),
            updated_at: row.map(|r| ts(r.9)),
            summary: sentence,
            status_since: ts(since),
            last_work_at: last_work.map(ts),
            checkin_at: w.and_then(|w| w.3).map(ts),
        });
    }
    let rank = |g: BoardGroup| match g {
        BoardGroup::Waiting => 0,
        BoardGroup::Working => 1,
        BoardGroup::Idle => 2,
    };
    let changed = |r: &BoardRow| r.updated_at.unwrap_or(r.status_since).max(r.status_since);
    out.sort_by(|a, b| rank(a.group).cmp(&rank(b.group)).then(changed(b).cmp(&changed(a))));
    Ok(Board { rows: out, checkins: state.config.status.checkins })
}

/// Whether a session gets a check-in now.
#[allow(
    clippy::too_many_arguments,
    reason = "each is one fact about the session, and the tests read better with them named"
)]
pub fn wants_checkin(
    status: &str,
    status_since: i64,
    last_work_at: Option<i64>,
    updated_at: Option<i64>,
    checkin_at: Option<i64>,
    window_ms: i64,
    now: i64,
) -> bool {
    let busy = match status {
        "working" => true,
        "idle" | "done" => last_work_at.unwrap_or(status_since) > now - window_ms,
        _ => false,
    };
    busy && updated_at.is_none_or(|u| now - u >= window_ms) && checkin_at.is_none_or(|c| now - c >= window_ms)
}

/// Whether the row itself rules out a check-in: an ongoing role, or a row the session cleared on purpose
/// (`cleared_at`, its last `--clear` while it has no row) that the person hasn't started a turn after
/// (`person_turn_at`, from Fleetlayer), within [`CLEARED_QUIET_MS`].
pub fn row_is_quiet(
    ongoing: bool,
    has_row: bool,
    cleared_at: Option<i64>,
    person_turn_at: Option<i64>,
    now: i64,
) -> bool {
    if ongoing {
        return true;
    }
    match cleared_at {
        Some(c) if !has_row => now - c < CLEARED_QUIET_MS && person_turn_at.is_none_or(|t| t <= c),
        _ => false,
    }
}

/// A working session's turn is real work unless it started within [`REPLY_WITHIN_MS`] of a check-in.
pub fn is_real_work(status: &str, status_since: i64, checkin_at: Option<i64>) -> bool {
    status == "working" && !checkin_at.is_some_and(|c| status_since >= c && status_since - c <= REPLY_WITHIN_MS)
}

/// What the check-in quotes from the session's row: its title, its progress, whether it's an ongoing role, and when
/// it was last updated.
pub struct RowQuote<'a> {
    pub title: &'a str,
    pub progress: Option<i64>,
    pub ongoing: bool,
    pub updated_at: i64,
}

/// The check-in's text.
pub fn checkin_text(row: Option<RowQuote>, now: i64) -> String {
    let current = match row {
        Some(r) => format!(
            "your row says \"{}\"{}, updated {} min ago",
            r.title,
            match (r.ongoing, r.progress) {
                // An ongoing role's row has no percentage, whatever was kept from before.
                (true, _) => " (an ongoing role)".to_string(),
                (false, Some(p)) => format!(", {p}%"),
                (false, None) => String::new(),
            },
            (now - r.updated_at) / MINUTE
        ),
        None => "you have no row yet".to_string(),
    };
    format!(
        "From the deck's status board: {current}. If your main task or its progress has changed, update it with one \
         call: `quietdeck status \"<short title>\" --progress <0-100> [--story sc-N] [--pr N]` ({STAGES}). If nothing \
         changed, run `quietdeck status --same`; with nothing on, `quietdeck status --clear`. Then carry on: no reply \
         needed."
    )
}

/// Since when the ticker last ran, for the overseer's health check.
static TICKED: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

/// The check-ins' problem: on, but the ticker hasn't run for five minutes.
pub fn problem(now: i64) -> Option<String> {
    let at = TICKED.load(std::sync::atomic::Ordering::Relaxed);
    (at > 0 && now - at > 5 * MINUTE)
        .then(|| format!("the status board's check-ins haven't run for {} min", (now - at) / MINUTE))
}

type TickLine = (
    String,
    String,
    Option<String>,
    String,
    i64,
    Option<i64>,
    Option<i64>,
    Option<String>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
);

/// One round: notes each running session's last real work, then sends the check-ins that are due.
pub async fn tick(state: &AppState, now: i64) -> anyhow::Result<usize> {
    let db = &state.db;
    let cfg = &state.config.status;
    let window = cfg.every_minutes.max(1) as i64 * MINUTE;
    let lines: Vec<TickLine> = sqlx::query_as(
        "SELECT s.node, s.session_id, s.tab, s.status, s.status_changed_at, w.last_work_at, w.checkin_at, \
           r.title, r.progress, r.updated_at, r.ongoing, \
           (SELECT MAX(h.at) FROM board_history h WHERE h.node = s.node AND h.session_id = s.session_id \
              AND h.source = 'clear') \
         FROM sessions s LEFT JOIN board_watch w ON w.node = s.node AND w.session_id = s.session_id \
           LEFT JOIN board_rows r ON r.node = s.node AND r.session_id = s.session_id \
         WHERE s.running = 1 AND s.closed_at IS NULL",
    )
    .fetch_all(db)
    .await?;
    let live = live(state).await;
    let mut sent = 0;
    for (node, session_id, tab, status, since, last_work, checkin, title, progress, updated, ongoing, cleared) in lines
    {
        if live.as_ref().is_some_and(|l| !l.keeps(&node, &session_id)) {
            continue;
        }
        let mut last_work = last_work;
        if is_real_work(&status, since, checkin) {
            last_work = Some(now);
        } else if last_work.is_none() && status != "blocked" && checkin.is_none() {
            // First seen idle: its last work ended when it went idle.
            last_work = Some(since);
        }
        sqlx::query(
            "INSERT INTO board_watch (node, session_id, last_work_at) VALUES (?, ?, ?) \
             ON CONFLICT (node, session_id) DO UPDATE SET last_work_at = excluded.last_work_at",
        )
        .bind(&node)
        .bind(&session_id)
        .bind(last_work)
        .execute(db)
        .await?;
        let person_turn_at = live
            .as_ref()
            .and_then(|l| l.turns.get(&(node.clone(), session_id.clone())))
            .filter(|t| t.by_person())
            .map(|t| t.at.as_millisecond());
        if !cfg.checkins
            || row_is_quiet(ongoing.is_some_and(|o| o != 0), title.is_some(), cleared, person_turn_at, now)
            || crate::presence::away()
            || tab.as_deref().is_some_and(|t| cfg.skips(t))
            || !wants_checkin(&status, since, last_work, updated, checkin, window, now)
        {
            continue;
        }
        let Some(row) = crate::store::sessions::get(db, &state.hub, &node, &session_id).await? else { continue };
        let quote = title.as_deref().map(|title| RowQuote {
            title,
            progress,
            ongoing: ongoing.is_some_and(|o| o != 0),
            updated_at: updated.unwrap_or(now),
        });
        let text = checkin_text(quote, now);
        // Noted before sending: a session that can't be reached isn't asked again every minute.
        sqlx::query("UPDATE board_watch SET checkin_at = ? WHERE node = ? AND session_id = ?")
            .bind(now)
            .bind(&node)
            .bind(&session_id)
            .execute(db)
            .await?;
        match crate::relay::deliver_to(db, &state.hub, &row, quietdeck_types::relay::DeliveryKind::Deck, text).await {
            Ok(_) => sent += 1,
            Err(e) => tracing::info!(%node, %session_id, error = %e, "a status check-in didn't reach its session"),
        }
    }
    sqlx::query(
        "DELETE FROM board_watch WHERE NOT EXISTS (SELECT 1 FROM sessions s WHERE s.node = board_watch.node \
                 AND s.session_id = board_watch.session_id AND s.running = 1)",
    )
    .execute(db)
    .await?;
    Ok(sent)
}

/// Runs for as long as the deck does.
pub async fn ticker(state: AppState) {
    loop {
        tokio::select! {
            _ = tokio::time::sleep(TICK) => {}
            _ = crate::state::until_stopping(state.stopping.clone()) => return,
        }
        match tick(&state, now_ms()).await {
            Ok(n) => {
                TICKED.store(now_ms(), std::sync::atomic::Ordering::Relaxed);
                if n > 0 {
                    tracing::info!(sent = n, "status board check-ins");
                }
            }
            Err(e) => tracing::warn!(error = %e, "status board round"),
        }
    }
}

#[cfg(test)]
mod tests {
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
        assert_eq!(
            story_link("https://app.shortcut.com/acme/story/12/some-title", None).unwrap().0,
            "sc-12".to_string()
        );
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
        let (n,): (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM board_watch WHERE checkin_at IS NOT NULL AND session_id IN ('s2', 's3')",
        )
        .fetch_one(&state.db)
        .await
        .unwrap();
        assert_eq!(n, 0, "and get no check-ins");
    }

    #[test]
    fn skip_tabs_match_whole_names_or_a_prefix_with_a_star() {
        let cfg =
            crate::config::StatusConfig { skip_tabs: vec!["say-rig-*".into(), "e2e".into()], ..Default::default() };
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
        set(&state, &coord, &BoardSet { title: Some("x".into()), progress: Some(10), ..Default::default() })
            .await
            .unwrap();
        set(&state, &coord, &BoardSet { clear: true, ..Default::default() }).await.unwrap();
        // Hours later, both still working: neither is asked.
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
        let quote = |progress, ongoing| RowQuote {
            title: "LTV for signed PDFs",
            progress,
            ongoing,
            updated_at: now - 41 * MINUTE,
        };
        let t = checkin_text(Some(quote(Some(40), false)), now);
        assert!(t.contains("\"LTV for signed PDFs\", 40%, updated 41 min ago"), "{t}");
        assert!(t.contains("quietdeck status --same"), "{t}");
        assert!(checkin_text(None, now).contains("you have no row yet"));
        // An ongoing role's row never quotes a percentage, even one kept from before it was ongoing.
        let t = checkin_text(Some(quote(Some(60), true)), now);
        assert!(
            t.contains("\"LTV for signed PDFs\" (an ongoing role), updated 41 min ago") && !t.contains("60%"),
            "{t}"
        );
    }
}
