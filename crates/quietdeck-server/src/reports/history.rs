//! A report's history: the one-line summaries of its changes, every version of its text (kept for a while, so a
//! broken edit can be undone from `quietdeck report show --version N`), and the check that refuses an edit taking out
//! most of the document (sc-11082: on 8 Dec 2026 a broken edit script published Work v1564, about 210 lines cut to 19,
//! and three edits had to be redone by hand).

use quietdeck_types::document::INBOX_ID;
use quietdeck_types::report::Report;

use super::{current, item_times};
use crate::db::{Db, ts};
use crate::error::{AppError, AppResult};

/// Every version of an open report from the last 48 hours is kept, and at least its last 200.
const KEEP_MS: i64 = 48 * 60 * 60 * 1000;
const KEEP_VERSIONS: i64 = 200;

/// A document under this many lines (not counting blank ones) may be cut to anything: short reports and clears.
const SMALL: usize = 20;

/// The report's latest changes, oldest first.
pub(super) async fn changes(db: &Db, report_id: i64) -> AppResult<Vec<quietdeck_types::reading::ReportChange>> {
    let rows: Vec<(i64, i64, String, String, i64, String)> = sqlx::query_as(
        "SELECT id, version, summary, cards, at, kind FROM report_changes WHERE report_id = ? ORDER BY id DESC LIMIT 20",
    )
    .bind(report_id)
    .fetch_all(db)
    .await?;
    let mut out: Vec<_> = rows
        .into_iter()
        .map(|r| quietdeck_types::reading::ReportChange {
            id: r.0,
            version: r.1,
            summary: r.2,
            cards: crate::db::from_json(&r.3).unwrap_or_default(),
            at: ts(r.4),
            reply: r.5 == "reply",
        })
        .collect();
    out.reverse();
    Ok(out)
}

/// Keeps this version of the report's text, in the transaction that wrote it, and prunes: versions older than 48
/// hours go, but an open report keeps its last 200 whatever their age. A closed report is History's (its Approve All
/// snapshots), so its versions go after 48 hours.
pub(super) async fn keep_version(
    tx: &mut sqlx::SqliteConnection,
    report_id: i64,
    version: i64,
    markdown: &str,
    now: i64,
) -> AppResult<()> {
    sqlx::query("INSERT OR REPLACE INTO report_versions (report_id, version, markdown, at) VALUES (?, ?, ?, ?)")
        .bind(report_id)
        .bind(version)
        .bind(markdown)
        .bind(now)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "DELETE FROM report_versions WHERE at < ? AND (\
           report_id IN (SELECT id FROM reports WHERE closed_at IS NOT NULL) \
           OR version <= (SELECT MAX(v.version) FROM report_versions v WHERE v.report_id = report_versions.report_id) - ?)",
    )
    .bind(now - KEEP_MS)
    .bind(KEEP_VERSIONS)
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// `GET /report`'s query: which document (as `DocQuery`), and which version of its text.
#[derive(serde::Deserialize, schemars::JsonSchema)]
pub struct ShowQuery {
    pub doc: Option<String>,
    /// An earlier version of the report's text (`quietdeck report show --version N`), while the deck keeps it: every
    /// version from the last 48 hours, and at least the last 200. Left out, the current one.
    pub version: Option<i64>,
}

/// `GET /report`: the document's open report, or with `version`, that version of its text (from `report_versions`)
/// in place of the live one. The rest (answers, changes, cards) is the report as it is now.
pub async fn show(db: &Db, doc: i64, version: Option<i64>) -> AppResult<Option<Report>> {
    let Some(mut r) = current(db, doc).await? else { return Ok(None) };
    let Some(version) = version.filter(|v| *v != r.version) else { return Ok(Some(r)) };
    let row: Option<(String, i64)> =
        sqlx::query_as("SELECT markdown, at FROM report_versions WHERE report_id = ? AND version = ?")
            .bind(r.id)
            .bind(version)
            .fetch_optional(db)
            .await?;
    let Some((markdown, at)) = row else {
        return Err(AppError::NotFound(format!(
            "report {} has no v{version} kept (it's at v{}): the deck keeps every version from the last 48 hours, and \
             at least the last 200",
            r.id, r.version
        )));
    };
    r.markdown = quietdeck_types::report::item_defaults_indented(&markdown);
    r.version = version;
    r.updated_at = ts(at);
    r.item_times = item_times(db, doc, &r.markdown, at).await?;
    Ok(Some(r))
}

/// Why an edit from `version` (text `before`) to `after` looks like a broken one and is refused unless it says
/// `allow_shrink`: it takes out more than 60% of the lines, or every section heading. A document under 20 lines is
/// never refused, and nor is the Inbox: it loses most of its items whenever the person archives a batch in Gmail (its
/// versions are still kept).
pub(super) fn shrink_problem(doc: i64, before: &str, after: &str, version: i64) -> Option<String> {
    let (old, new) = (lines(before), lines(after));
    if old < SMALL || doc == INBOX_ID {
        return None;
    }
    let then = if new * 10 < old * 4 {
        format!("v{version} has {old} lines and this has {new}")
    } else if headings(before) > 0 && headings(after) == 0 {
        let n = headings(before);
        format!("v{version} has {n} section heading{} and this has none", if n == 1 { "" } else { "s" })
    } else {
        return None;
    };
    Some(format!(
        "{then}: an edit that takes out most of the document is usually a broken one, so it's refused. Check your text \
         against `quietdeck report show`; if you mean it, pass allow_shrink (`quietdeck report set --allow-shrink`) to \
         replace it anyway"
    ))
}

/// The lines that aren't blank.
fn lines(markdown: &str) -> usize {
    markdown.lines().filter(|l| !l.trim().is_empty()).count()
}

/// The Markdown headings (`#` to `######`), outside fenced code.
fn headings(markdown: &str) -> usize {
    let mut fenced = false;
    let mut n = 0;
    for line in markdown.lines().map(str::trim_start) {
        if line.starts_with("```") || line.starts_with("~~~") {
            fenced = !fenced;
            continue;
        }
        let hashes = line.chars().take_while(|c| *c == '#').count();
        if !fenced && (1..=6).contains(&hashes) && line[hashes..].chars().next().is_none_or(char::is_whitespace) {
            n += 1;
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use quietdeck_types::action::SessionRef;
    use quietdeck_types::document::{Document, DocumentKind, INBOX_ID};
    use quietdeck_types::report::ReportSet;

    use super::*;
    use crate::reports::tests::me;
    use crate::state::AppState;

    /// A document of `n` lines under one heading.
    fn long(n: usize) -> String {
        let items: Vec<String> = (1..n).map(|i| format!("- item {i}")).collect();
        format!("# Needs you\n\n{}\n", items.join("\n"))
    }

    fn set(markdown: &str, base: Option<i64>, allow_shrink: bool) -> ReportSet {
        ReportSet { markdown: markdown.into(), base, new: false, change: None, allow_shrink }
    }

    async fn work_doc(state: &AppState) -> (Document, SessionRef) {
        let work = crate::reports::tests::doc_of(state, "Work", DocumentKind::Work, ("agents", "overseer")).await;
        (work, SessionRef { node: "agents".into(), tab: "overseer".into(), session_id: None })
    }

    async fn write(state: &AppState, req: ReportSet) -> AppResult<Report> {
        super::super::set(state, &me(), &super::super::inbox(&state.db).await.unwrap(), req).await
    }

    #[tokio::test]
    async fn every_version_is_kept_and_show_returns_an_earlier_one() {
        let state = AppState::for_tests().await;
        write(&state, set("# One\n", None, false)).await.unwrap();
        write(&state, set("# Two\n", Some(1), false)).await.unwrap();
        let r = write(&state, set("# Three\n", Some(2), false)).await.unwrap();
        assert_eq!(r.version, 3);
        let v1 = show(&state.db, INBOX_ID, Some(1)).await.unwrap().unwrap();
        assert_eq!((v1.version, v1.markdown.as_str(), v1.id), (1, "# One\n", r.id));
        let live = show(&state.db, INBOX_ID, Some(3)).await.unwrap().unwrap();
        assert_eq!(live.markdown, "# Three\n");
        assert_eq!(show(&state.db, INBOX_ID, None).await.unwrap().unwrap().markdown, "# Three\n");
        let gone = show(&state.db, INBOX_ID, Some(9)).await.unwrap_err();
        assert!(gone.to_string().contains("no v9 kept (it's at v3)"), "{gone}");
    }

    #[tokio::test]
    async fn versions_older_than_48_hours_go_unless_among_the_last_200() {
        let state = AppState::for_tests().await;
        let r = write(&state, set("# v1\n", None, false)).await.unwrap();
        let old = crate::db::now_ms() - KEEP_MS - 60_000;
        // 250 versions written three days ago, then one more now: the newest 200 of them stay, whatever their age.
        let mut tx = crate::db::write_tx(&state.db).await.unwrap();
        for v in 2..=251 {
            keep_version(&mut tx, r.id, v, &format!("# v{v}\n"), old).await.unwrap();
        }
        tx.commit().await.unwrap();
        let mut tx = crate::db::write_tx(&state.db).await.unwrap();
        keep_version(&mut tx, r.id, 252, "# v252\n", crate::db::now_ms()).await.unwrap();
        tx.commit().await.unwrap();
        let kept: Vec<(i64,)> =
            sqlx::query_as("SELECT version FROM report_versions WHERE report_id = ? ORDER BY version")
                .bind(r.id)
                .fetch_all(&state.db)
                .await
                .unwrap();
        // v1 was written just now, so it stays too.
        let kept: Vec<i64> = kept.into_iter().map(|(v,)| v).collect();
        assert_eq!(kept.len(), 201);
        assert_eq!((kept[0], kept[1], kept[200]), (1, 53, 252));

        // Once the report is closed (the next round starts), its versions go when they're 48 hours old.
        let next =
            ReportSet { markdown: "# Next round\n".into(), base: None, new: true, change: None, allow_shrink: false };
        write(&state, next).await.unwrap();
        let left: Vec<(i64,)> =
            sqlx::query_as("SELECT version FROM report_versions WHERE report_id = ? ORDER BY version")
                .bind(r.id)
                .fetch_all(&state.db)
                .await
                .unwrap();
        assert_eq!(left, vec![(1,), (252,)], "only the versions under 48 hours old");
    }

    #[tokio::test]
    async fn an_edit_that_takes_out_most_of_the_document_is_refused_unless_it_says_so() {
        let state = AppState::for_tests().await;
        let (work, overseer) = work_doc(&state).await;
        let put = |req| super::super::set(&state, &overseer, &work, req);
        put(set(&long(210), None, false)).await.unwrap();
        let cut = long(19);
        let refused = put(set(&cut, Some(1), false)).await.unwrap_err();
        assert!(matches!(refused, AppError::Conflict(_)), "{refused}");
        assert!(refused.to_string().contains("v1 has 210 lines and this has 19"), "{refused}");
        assert!(refused.to_string().contains("--allow-shrink"), "{refused}");
        assert_eq!(show(&state.db, work.id, None).await.unwrap().unwrap().version, 1, "nothing was written");

        // Every heading gone, most lines kept: refused too.
        let flat = long(210).replace("# Needs you\n", "Needs you\n");
        let refused = put(set(&flat, Some(1), false)).await.unwrap_err();
        assert!(refused.to_string().contains("v1 has 1 section heading and this has none"), "{refused}");

        // Taking out 60% or less is an ordinary edit.
        put(set(&long(84), Some(1), false)).await.unwrap();
        // With allow_shrink it goes through, and the version before stays readable.
        let r = put(set(&cut, Some(2), true)).await.unwrap();
        assert_eq!((r.version, r.markdown.lines().count()), (3, 20));
        assert_eq!(show(&state.db, work.id, Some(2)).await.unwrap().unwrap().markdown, long(84));
    }

    #[tokio::test]
    async fn the_inbox_takes_a_big_cut_without_allow_shrink_and_keeps_the_version_before() {
        // The person archived most of the mail in Gmail, and triage takes those items off.
        let state = AppState::for_tests().await;
        write(&state, set(&long(210), None, false)).await.unwrap();
        let r = write(&state, set(&long(19), Some(1), false)).await.unwrap();
        assert_eq!(r.version, 2);
        assert_eq!(show(&state.db, INBOX_ID, Some(1)).await.unwrap().unwrap().markdown, long(210));
    }

    #[tokio::test]
    async fn small_documents_and_a_new_report_are_never_refused() {
        let state = AppState::for_tests().await;
        let (work, overseer) = work_doc(&state).await;
        let put = |req| super::super::set(&state, &overseer, &work, req);
        put(set(&long(19), None, false)).await.unwrap();
        put(set("All quiet.\n", Some(1), false)).await.unwrap();
        put(set(&long(100), Some(2), false)).await.unwrap();
        let new =
            ReportSet { markdown: "# Next round\n".into(), base: None, new: true, change: None, allow_shrink: false };
        // A new report (the Inbox's next round; Work is never replaced) starts at version 1 whatever came before.
        write(&state, set(&long(100), None, false)).await.unwrap();
        let r = write(&state, new).await.unwrap();
        assert_eq!(r.version, 1);
    }

    #[tokio::test]
    async fn clearing_a_long_fyi_list_isnt_refused_and_keeps_the_version_before() {
        let state = AppState::for_tests().await;
        let work = crate::reports::tests::doc_of(&state, "Work", DocumentKind::Work, ("agents", "overseer")).await;
        let overseer = SessionRef { node: "agents".into(), tab: "overseer".into(), session_id: None };
        let fyi: Vec<String> = (1..=40).map(|i| format!("- `s{i}` finished.")).collect();
        let md = format!("# Needs you\n\n1. **ci:** look?\n\n## FYI\n\n{}\n", fyi.join("\n"));
        super::super::set(&state, &overseer, &work, set(&md, None, false)).await.unwrap();
        let cleared = super::super::fyi_clear(&state, &work).await.unwrap().unwrap();
        assert_eq!(cleared.version, 2);
        assert!(!cleared.markdown.contains("FYI"), "{}", cleared.markdown);
        assert_eq!(show(&state.db, work.id, Some(1)).await.unwrap().unwrap().markdown, md);
        assert_eq!(show(&state.db, work.id, Some(2)).await.unwrap().unwrap().markdown, cleared.markdown);
    }

    #[test]
    fn headings_outside_code_are_counted() {
        assert_eq!(headings("# One\n## Two\n#hashtag\n```\n# not\n```\n####### seven\n"), 2);
        assert_eq!(lines("a\n\n  \nb\n"), 2);
        assert!(shrink_problem(2, &long(30), &long(25), 4).is_none());
        assert!(shrink_problem(INBOX_ID, &long(210), &long(19), 4).is_none());
    }
}
