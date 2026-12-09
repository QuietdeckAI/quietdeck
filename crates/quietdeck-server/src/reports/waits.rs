//! An entry that waits on a pull request or a story clears itself (sc-11153): when the PR is merged or closed, or the
//! story reaches Done, every open report's tag that names it (`quietdeck_types::waits`) is answered for him, as if
//! he'd pressed its button ("Done" when the Ask offers it), and the agent that wrote it is told why, so it takes the
//! entry off (Nathan, 28 Nov: "taking it off the work tab right away so i don't have to click Done - that's exactly
//! what i want for everything whenever possible").
//!
//! The deck hears pull requests itself, from Fleetlayer's GitHub events (`github.pull_request`, closed) on the
//! channels in QUIETDECK_FLEETLAYER_PR_CHANNELS. Fleetlayer has no Shortcut events, so a story's Done comes from
//! whoever sees it (`quietdeck report resolve sc-N`, `POST /report/resolve`), as can a PR's on a deck without them.

use axum::Json;
use axum::extract::State;
use quietdeck_types::report::{AnswerKind, ReportAnswerAdd};
use quietdeck_types::waits::{Happened, ReportResolve, ReportResolved, Target, waiting};

use super::{ROW, ReportRow, answer_for};
use crate::auth::Authed;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// `POST /report/resolve`.
pub async fn report_resolve(
    State(state): State<AppState>,
    Authed(_): Authed,
    Json(req): Json<ReportResolve>,
) -> AppResult<Json<ReportResolved>> {
    garde::Validate::validate(&req).map_err(|e| AppError::BadRequest(e.to_string()))?;
    let Some(target) = Target::parse(&req.target) else {
        return Err(AppError::BadRequest(format!(
            "`{}` isn't a pull request (owner/repo#N or its URL) or a story (sc-N or its URL)",
            req.target
        )));
    };
    match (&target, req.happened) {
        (Target::Pr(_), Happened::Done) => Err(AppError::BadRequest("a pull request is merged or closed".into())),
        (Target::Story(_), Happened::Merged | Happened::Closed) => {
            Err(AppError::BadRequest("a story is done (`happened: done`)".into()))
        }
        _ => Ok(Json(ReportResolved { answered: resolve(&state, &target, req.happened).await? as u32 })),
    }
}

/// A GitHub pull request event that closes one: Fleetlayer's GitHub reader sends `github.pull_request` with the
/// repository, the number, `action: closed` and `merged`. Only that reader may send `github.*` kinds.
pub fn closed_pr(kind: &str, body: &serde_json::Value) -> Option<(Target, Happened)> {
    if kind != "github.pull_request" || body["action"].as_str() != Some("closed") {
        return None;
    }
    let target = Target::pr(body["repository"].as_str()?, body["number"].as_i64()?);
    Some((target, if body["merged"].as_bool() == Some(true) { Happened::Merged } else { Happened::Closed }))
}

/// What happened, in words for the writer.
fn what(target: &Target, happened: Happened) -> String {
    match happened {
        Happened::Merged => format!("{target} was merged"),
        Happened::Closed => format!("{target} was closed without merging"),
        Happened::Done => format!("{target} reached Done"),
    }
}

/// The writer's message when the deck answered for him.
pub(super) fn told(why: &str, version: i64, about: &str, control: &str, value: &str) -> String {
    format!(
        "From the deck: {why}, so it answered for him on the report (version {version}), \"{about}\" [{control}]: \
         {value}\n\nThe entry waited on that. Check it where that's cheap, then take the entry out (or rewrite it, if \
         something is still left for him)."
    )
}

/// Answers every open report's unanswered tag that waits on `target`. Returns how many it answered.
pub async fn resolve(state: &AppState, target: &Target, happened: Happened) -> AppResult<usize> {
    let rows: Vec<ReportRow> =
        sqlx::query_as(sqlx::AssertSqlSafe(format!("{ROW} WHERE closed_at IS NULL AND sample = 0 ORDER BY id")))
            .fetch_all(&state.db)
            .await?;
    let why = what(target, happened);
    let mut answered = 0;
    for r in rows {
        for w in waiting(&r.markdown) {
            if !w.targets.contains(target) {
                continue;
            }
            let (already,): (i64,) = sqlx::query_as(
                "SELECT COUNT(*) FROM report_answers WHERE report_id = ? AND control = ? AND kind = 'choice'",
            )
            .bind(r.id)
            .bind(&w.key)
            .fetch_one(&state.db)
            .await?;
            if already > 0 {
                continue;
            }
            let mut why = why.clone();
            let others: Vec<String> = w.targets.iter().filter(|t| *t != target).map(Target::to_string).collect();
            if !others.is_empty() {
                why.push_str(&format!(" (it named {} too)", others.join(", ")));
            }
            let value =
                w.options.iter().find(|o| o.eq_ignore_ascii_case("done")).cloned().unwrap_or_else(|| why.clone());
            let add = ReportAnswerAdd {
                report_id: r.id,
                report_version: r.version,
                control: w.key.clone(),
                kind: AnswerKind::Choice,
                about: w.text.chars().take(2000).collect(),
                value,
                cards: None,
            };
            match answer_for(state, add, Some(why)).await {
                Ok(_) => answered += 1,
                Err(e) => tracing::warn!(report = r.id, entry = %w.key, error = %e, "answering an entry for {target}"),
            }
        }
    }
    if answered > 0 {
        tracing::info!(%target, answered, "entries waiting on it answered");
    }
    Ok(answered)
}

#[cfg(test)]
mod tests {
    use quietdeck_types::action::SessionRef;
    use quietdeck_types::document::DocumentKind;
    use quietdeck_types::report::ReportSet;

    use super::*;
    use crate::reports::tests::{doc_of, me};

    #[test]
    fn only_a_closed_pull_request_closes_anything() {
        let ev = |action: &str, merged: bool| {
            serde_json::json!({"event": "pull_request", "action": action, "repository": "QuietdeckAI/quietdeck",
                               "number": 16, "pr": true, "merged": merged})
        };
        let pr = Target::Pr("quietdeckai/quietdeck#16".into());
        assert_eq!(closed_pr("github.pull_request", &ev("closed", true)), Some((pr.clone(), Happened::Merged)));
        assert_eq!(closed_pr("github.pull_request", &ev("closed", false)), Some((pr, Happened::Closed)));
        assert_eq!(closed_pr("github.pull_request", &ev("opened", false)), None);
        assert_eq!(closed_pr("github.workflow_run", &ev("closed", true)), None);
        assert_eq!(closed_pr("github.pull_request", &serde_json::json!({"action": "closed"})), None);
    }

    async fn write(state: &AppState, who: &SessionRef, doc: &quietdeck_types::document::Document, md: &str) -> i64 {
        let set = ReportSet { markdown: md.into(), base: None, new: true, change: None, allow_shrink: false };
        crate::reports::set(state, who, doc, set).await.unwrap().id
    }

    async fn answers(state: &AppState, doc: i64) -> Vec<(String, String)> {
        let r = crate::reports::current(&state.db, doc).await.unwrap().unwrap();
        r.answers.iter().map(|a| (a.control.clone(), a.value.clone())).collect()
    }

    #[tokio::test]
    async fn a_merged_pr_or_a_done_story_answers_what_waits_on_it_once() {
        let state = AppState::for_tests().await;
        let inbox = crate::reports::inbox(&state.db).await.unwrap();
        write(
            &state,
            &me(),
            &inbox,
            "- <Ask id=\"merge\" options=\"Done|Not yet\" pr=\"QuietdeckAI/quietdeck#16\">Done when merged</Ask>\n\
             - <Ask id=\"story\" options=\"Yes|No\" story=\"sc-7\">Ship it?</Ask>\n\
             - <Ask id=\"other\" options=\"Done\" pr=\"QuietdeckAI/quietdeck#17\">Another PR</Ask>\n",
        )
        .await;
        let work = doc_of(&state, "Work", DocumentKind::Work, ("agents", "overseer")).await;
        let overseer = SessionRef { node: "agents".into(), tab: "overseer".into(), session_id: None };
        write(
            &state,
            &overseer,
            &work,
            "# Needs you\n\n1. **billing has a PR waiting for your review:** #16.\n   \
             <Question id=\"q_203\" pr=\"https://github.com/QuietdeckAI/quietdeck/pull/16\"/>\n",
        )
        .await;
        let pr16 = Target::parse("QuietdeckAI/quietdeck#16").unwrap();
        assert_eq!(resolve(&state, &Target::parse("a/b#16").unwrap(), Happened::Merged).await.unwrap(), 0);
        assert_eq!(resolve(&state, &pr16, Happened::Merged).await.unwrap(), 2, "the Inbox's Ask and Work's line");
        assert_eq!(resolve(&state, &pr16, Happened::Merged).await.unwrap(), 0, "answered once");
        assert_eq!(resolve(&state, &Target::Story("sc-7".into()), Happened::Done).await.unwrap(), 1);
        let story = ("story".to_string(), "sc-7 reached Done".to_string());
        assert_eq!(answers(&state, inbox.id).await, [("merge".to_string(), "Done".to_string()), story]);
        let merged = ("waits:quietdeckai/quietdeck#16".to_string(), "quietdeckai/quietdeck#16 was merged".to_string());
        assert_eq!(answers(&state, work.id).await, [merged]);
    }

    #[test]
    fn the_writer_hears_why() {
        let t = told("a/b#1 was merged", 3, "Done when merged", "merge", "Done");
        assert!(t.starts_with("From the deck: a/b#1 was merged, so it answered for him"), "{t}");
        assert!(t.contains("[merge]: Done") && t.contains("take the entry out"), "{t}");
    }
}
