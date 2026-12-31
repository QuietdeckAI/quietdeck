//! Nothing gets dropped (sc-9098): the tasks on the person's own board that are overdue, due soon or bills, as a
//! runner lists them (`runner.due_watch`), checked against the Work document. A task that isn't on Work is named to
//! Work's writer (the overseer) in one short message, at most once every [`RETELL_MS`] per task, whether or not the
//! person is around: the point is that Work is right when they next look. On 4 Dec 2026 three bills sat unseen for
//! two weeks behind 70 other stories because nothing compared the board with Work.
//!
//! `/healthz/overseer` names two problems apart, so the alert says which part broke: a task missing from Work for
//! over [`MISSING_MS`] (the overseer isn't getting or acting on what it's told), and a list older than
//! [`LIST_STALE_MS`] (the runner stopped listing).

use quietdeck_types::node::DueTask;
use quietdeck_types::relay::DeliveryKind;

use crate::db::Db;
use crate::state::AppState;

const HOUR: i64 = 3600 * 1000;
/// A task the overseer was told about is named again after this long, if it's still not on Work.
const RETELL_MS: i64 = 6 * HOUR;
/// Missing from Work this long: the health check fails.
pub const MISSING_MS: i64 = 2 * HOUR;
/// The runner lists hourly: a list this old means it stopped.
pub const LIST_STALE_MS: i64 = 3 * HOUR;
/// A task whose Work entry cleared itself is left alone this long, or until the runner's list drops it (sc-11802).
const CLEARED_MS: i64 = 24 * HOUR;

/// A runner's list, replacing the last.
pub async fn listed(state: &AppState, node: &str, tasks: &[DueTask], now: i64) -> anyhow::Result<()> {
    let mut tx = state.db.begin().await?;
    let ids: Vec<&str> = tasks.iter().map(|t| t.id.as_str()).collect();
    let keep = serde_json::to_string(&ids)?;
    sqlx::query("DELETE FROM due_tasks WHERE id NOT IN (SELECT value FROM json_each(?))")
        .bind(&keep)
        .execute(&mut *tx)
        .await?;
    for t in tasks {
        sqlx::query(
            "INSERT INTO due_tasks (id, title, deadline, labels, node) VALUES (?, ?, ?, ?, ?) ON CONFLICT (id) DO \
             UPDATE SET title = excluded.title, deadline = excluded.deadline, labels = excluded.labels, \
             node = excluded.node",
        )
        .bind(&t.id)
        .bind(&t.title)
        .bind(&t.deadline)
        .bind(serde_json::to_string(&t.labels)?)
        .bind(node)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query(
        "INSERT INTO overseer_watch (id, ticked_at, due_listed_at) VALUES (1, ?1, ?1) ON CONFLICT (id) DO UPDATE \
         SET due_listed_at = excluded.due_listed_at",
    )
    .bind(now)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// The story numbers named in some text: `sc-8697` and Shortcut links (`/story/8697`).
pub(crate) fn story_numbers(text: &str, into: &mut std::collections::HashSet<String>) {
    let lower = text.to_ascii_lowercase();
    for marker in ["sc-", "/story/"] {
        let mut rest = lower.as_str();
        while let Some(i) = rest.find(marker) {
            let after = &rest[i + marker.len()..];
            let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
            let before_ok = i == 0 || !rest.as_bytes()[i - 1].is_ascii_alphanumeric() || marker == "/story/";
            if !digits.is_empty() && before_ok {
                into.insert(digits);
            }
            rest = after;
        }
    }
}

/// The story numbers on Work: in its open report and on its open cards.
async fn on_work(db: &Db, node: &str, tab: &str) -> anyhow::Result<std::collections::HashSet<String>> {
    let mut found = std::collections::HashSet::new();
    let markdown: Option<(String,)> = sqlx::query_as(
        "SELECT r.markdown FROM reports r JOIN documents d ON d.id = r.document_id WHERE r.closed_at IS NULL \
         AND d.kind = 'work' AND d.removed_at IS NULL AND d.writer_node = ? AND d.writer_tab = ? \
         ORDER BY r.id DESC LIMIT 1",
    )
    .bind(node)
    .bind(tab)
    .fetch_optional(db)
    .await?;
    if let Some((m,)) = markdown {
        story_numbers(&m, &mut found);
    }
    let cards: Vec<(String,)> =
        sqlx::query_as("SELECT input FROM cards WHERE account = ? AND state IN ('open', 'handed_off', 'failed')")
            .bind(quietdeck_types::document::SESSIONS_ACCOUNT)
            .fetch_all(db)
            .await?;
    for (input,) in cards {
        story_numbers(&input, &mut found);
    }
    Ok(found)
}

fn number(id: &str) -> Option<&str> {
    let n = id.rsplit(['-', '/']).next()?;
    (!n.is_empty() && n.chars().all(|c| c.is_ascii_digit())).then_some(n)
}

/// An entry that named these stories cleared itself (`reports::waits`): the due check skips their tasks for a day.
pub async fn cleared(db: &Db, named: &str, now: i64) -> anyhow::Result<()> {
    let mut numbers = std::collections::HashSet::new();
    story_numbers(named, &mut numbers);
    let ids: Vec<(String,)> = sqlx::query_as("SELECT id FROM due_tasks").fetch_all(db).await?;
    for (id,) in ids.into_iter().filter(|(id,)| number(id).is_some_and(|n| numbers.contains(n))) {
        sqlx::query("UPDATE due_tasks SET cleared_at = ?, missing_since = NULL WHERE id = ?")
            .bind(now)
            .bind(&id)
            .execute(db)
            .await?;
    }
    Ok(())
}

/// Compare the list with Work and tell Work's writer what's missing. Run on the overseer watch's tick.
pub async fn check(state: &AppState, now: i64) -> anyhow::Result<()> {
    let writer: Option<(String, String)> = sqlx::query_as(
        "SELECT writer_node, writer_tab FROM documents WHERE kind = 'work' AND removed_at IS NULL \
         AND writer_node IS NOT NULL AND writer_tab IS NOT NULL ORDER BY position, id LIMIT 1",
    )
    .fetch_optional(&state.db)
    .await?;
    let Some((node, tab)) = writer else { return Ok(()) };
    type Row = (String, String, Option<String>, Option<i64>, Option<i64>, Option<i64>);
    let tasks: Vec<Row> = sqlx::query_as(
        "SELECT id, title, deadline, missing_since, told_at, cleared_at FROM due_tasks \
         ORDER BY deadline IS NULL, deadline, id",
    )
    .fetch_all(&state.db)
    .await?;
    if tasks.is_empty() {
        return Ok(());
    }
    let work = on_work(&state.db, &node, &tab).await?;
    let mut tell = vec![];
    for (id, title, deadline, missing_since, told_at, cleared_at) in tasks {
        let cleared = cleared_at.is_some_and(|at| now - at < CLEARED_MS);
        let present = cleared || number(&id).is_some_and(|n| work.contains(n));
        if present {
            if missing_since.is_some() {
                sqlx::query("UPDATE due_tasks SET missing_since = NULL WHERE id = ?")
                    .bind(&id)
                    .execute(&state.db)
                    .await?;
            }
            continue;
        }
        if missing_since.is_none() {
            sqlx::query("UPDATE due_tasks SET missing_since = ? WHERE id = ?")
                .bind(now)
                .bind(&id)
                .execute(&state.db)
                .await?;
        }
        if told_at.is_none_or(|at| now - at >= RETELL_MS) {
            tell.push((id, title, deadline));
        }
    }
    if tell.is_empty() {
        return Ok(());
    }
    let today = jiff::tz::TimeZone::system().to_datetime(jiff::Timestamp::now()).date().to_string();
    let lines: Vec<String> = tell
        .iter()
        .map(|(id, title, deadline)| match deadline {
            Some(d) if *d < today => format!("- {id} {title} (overdue: due {d})"),
            Some(d) => format!("- {id} {title} (due {d})"),
            None => format!("- {id} {title} (a bill, no deadline set)"),
        })
        .collect();
    let body = format!(
        "From the deck: due soon and not on Work:\n{}\n\nPut each under Due soon (or close it if it's done), then end \
         your turn.",
        lines.join("\n")
    );
    let to = format!("{tab}@{node}");
    match crate::relay::send(&state.db, &state.hub, &to, DeliveryKind::Deck, body).await {
        Ok(_) => {
            for (id, _, _) in &tell {
                sqlx::query("UPDATE due_tasks SET told_at = ? WHERE id = ?")
                    .bind(now)
                    .bind(id)
                    .execute(&state.db)
                    .await?;
            }
        }
        Err(e) => tracing::info!(%to, error = %e, "the overseer didn't get the tasks missing from Work"),
    }
    Ok(())
}

/// The health check's problems at `now`, and how many tasks have been missing too long.
pub async fn problems(db: &Db, now: i64) -> anyhow::Result<(Vec<String>, i64)> {
    let mut out = vec![];
    let late: Vec<(String,)> =
        sqlx::query_as("SELECT id FROM due_tasks WHERE missing_since IS NOT NULL AND missing_since <= ? ORDER BY id")
            .bind(now - MISSING_MS)
            .fetch_all(db)
            .await?;
    if !late.is_empty() {
        let ids: Vec<&str> = late.iter().map(|r| r.0.as_str()).collect();
        out.push(format!("due tasks missing from Work for over 2 hours: {}", ids.join(", ")));
    }
    let listed: Option<(Option<i64>,)> =
        sqlx::query_as("SELECT due_listed_at FROM overseer_watch WHERE id = 1").fetch_optional(db).await?;
    if let Some((Some(at),)) = listed
        && now - at > LIST_STALE_MS
    {
        let iso = jiff::Timestamp::from_millisecond(at).map(|t| t.to_string()).unwrap_or_default();
        out.push(format!("the runner's list of tasks due hasn't come since {iso}"));
    }
    Ok((out, late.len() as i64))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(id: &str, deadline: Option<&str>) -> DueTask {
        DueTask { id: id.into(), title: format!("Pay {id}"), deadline: deadline.map(Into::into), labels: vec![] }
    }

    #[tokio::test]
    async fn a_due_task_missing_from_work_is_tracked_until_it_appears_and_a_stale_list_shows_apart() {
        let state = AppState::for_tests().await;
        let now = crate::db::now_ms();
        sqlx::query("INSERT INTO documents (slug, name, tab, kind, writer_node, writer_tab, created_at) VALUES ('work', 'Work', 'Work', 'work', 'laptop', 'overseer', 0)")
            .execute(&state.db)
            .await
            .unwrap();
        let (doc,): (i64,) =
            sqlx::query_as("SELECT id FROM documents WHERE slug = 'work'").fetch_one(&state.db).await.unwrap();
        sqlx::query("INSERT INTO reports (markdown, posted_node, posted_tab, created_at, updated_at, document_id) VALUES ('# Due soon\n- Pay the electrician (sc-8697)', 'laptop', 'overseer', 0, 0, ?)")
            .bind(doc)
            .execute(&state.db)
            .await
            .unwrap();
        listed(&state, "agents", &[task("sc-8697", Some("2026-12-20")), task("sc-8696", Some("2026-12-29"))], now)
            .await
            .unwrap();
        // The overseer isn't connected, so telling it fails; the check still notes what's missing.
        check(&state, now).await.unwrap();
        let missing: Vec<(String, Option<i64>)> =
            sqlx::query_as("SELECT id, missing_since FROM due_tasks ORDER BY id").fetch_all(&state.db).await.unwrap();
        assert_eq!(
            missing,
            [("sc-8696".to_string(), Some(now)), ("sc-8697".to_string(), None)],
            "only the one not on Work"
        );
        assert_eq!(problems(&state.db, now).await.unwrap(), (vec![], 0), "not missing for long yet");
        let later = now + MISSING_MS + 1;
        let (late, n) = problems(&state.db, later).await.unwrap();
        assert_eq!(n, 1);
        assert!(late[0].contains("sc-8696"), "{late:?}");
        // The overseer puts it on Work: no longer missing.
        sqlx::query("UPDATE reports SET markdown = markdown || '\n- Water bill https://app.shortcut.com/x/story/8696'")
            .execute(&state.db)
            .await
            .unwrap();
        check(&state, later).await.unwrap();
        assert_eq!(problems(&state.db, later).await.unwrap(), (vec![], 0));
        // The runner stops listing: its own problem, apart from the overseer's.
        let (stale, n) = problems(&state.db, now + LIST_STALE_MS + 1).await.unwrap();
        assert_eq!(n, 0);
        assert!(stale[0].contains("list of tasks due"), "{stale:?}");
        // A new list replaces the last: a task that's gone (paid) goes.
        listed(&state, "agents", &[task("sc-8696", Some("2026-12-29"))], later).await.unwrap();
        let (left,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM due_tasks").fetch_one(&state.db).await.unwrap();
        assert_eq!(left, 1);
    }

    #[tokio::test]
    async fn a_task_whose_entry_cleared_itself_is_left_alone_for_a_day() {
        let state = AppState::for_tests().await;
        let now = crate::db::now_ms();
        sqlx::query("INSERT INTO documents (slug, name, tab, kind, writer_node, writer_tab, created_at) VALUES ('work', 'Work', 'Work', 'work', 'laptop', 'overseer', 0)")
            .execute(&state.db)
            .await
            .unwrap();
        listed(&state, "agents", &[task("sc-9210", Some("2026-12-20")), task("sc-9211", None)], now).await.unwrap();
        // The overseer took sc-9210 off Work when its PR merged; the runner's list still has it.
        cleared(&state.db, "docspring/docspring#1473 Merge the fix (sc-9210)", now).await.unwrap();
        check(&state, now).await.unwrap();
        let rows = || async {
            let r: Vec<(String, Option<i64>)> = sqlx::query_as("SELECT id, missing_since FROM due_tasks ORDER BY id")
                .fetch_all(&state.db)
                .await
                .unwrap();
            r
        };
        assert_eq!(rows().await, [("sc-9210".into(), None), ("sc-9211".into(), Some(now))], "only the other one");
        // A new list that still has it doesn't undo that.
        listed(&state, "agents", &[task("sc-9210", Some("2026-12-20"))], now + HOUR).await.unwrap();
        check(&state, now + HOUR).await.unwrap();
        assert_eq!(rows().await, [("sc-9210".into(), None)]);
        // Still open a day later: named again.
        let day = now + CLEARED_MS;
        check(&state, day).await.unwrap();
        assert_eq!(rows().await, [("sc-9210".into(), Some(day))]);
    }

    #[test]
    fn story_numbers_are_found_by_id_and_by_link() {
        let mut found = std::collections::HashSet::new();
        story_numbers(
            "Pay it (SC-8697), see https://app.shortcut.com/docspring/story/7612/x; disc-55 isn't one",
            &mut found,
        );
        let mut got: Vec<_> = found.into_iter().collect();
        got.sort();
        assert_eq!(got, ["7612", "8697"]);
        assert_eq!(number("sc-8697"), Some("8697"));
        assert_eq!(number("PROJ-12"), Some("12"));
        assert_eq!(number("sc-"), None);
    }
}
