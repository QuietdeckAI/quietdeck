//! Telling agents about his messages that didn't reach them when he wrote them.

use quietdeck_types::relay::DeliveryKind;

use crate::db::now_ms;
use crate::error::AppResult;
use crate::state::AppState;

/// His messages that didn't reach the agent when he wrote them wait for `quietdeck report answers`; this tells the
/// agent once they do, retried every minute until the message gets through (29 Nov 2026: one waited unnoticed while
/// the agent was online and working). A minute's grace first, so it never races the first try.
pub async fn nudge_waiting_answers(state: &AppState, now: i64) -> AppResult<usize> {
    let rows: Vec<(i64, String, String, i64)> = sqlx::query_as(
        "SELECT a.id, r.posted_node, r.posted_tab, r.document_id FROM report_answers a JOIN reports r ON r.id = a.report_id \
         WHERE a.picked_up_at IS NULL AND a.nudged_at IS NULL AND a.kind != 'reply' AND r.closed_at IS NULL \
         AND a.answered_at < ? AND a.answered_at > ? ORDER BY a.id",
    )
    .bind(now - NUDGE_AFTER_MS)
    .bind(now - NUDGE_WITHIN_MS)
    .fetch_all(&state.db)
    .await?;
    let mut by_agent: std::collections::BTreeMap<(String, String, i64), Vec<i64>> = Default::default();
    for (id, node, tab, doc) in rows {
        by_agent.entry((node, tab, doc)).or_default().push(id);
    }
    let mut nudged = 0;
    for ((node, tab, doc), ids) in by_agent {
        let slug = crate::documents::get(&state.db, doc).await.map(|d| d.slug).unwrap_or_default();
        let to = format!("{tab}@{node}");
        let text = format!(
            "From the deck: {} from him on the {slug} report didn't reach you when he wrote {}. Run `quietdeck \
             report answers{}` to read {} and act on {}.",
            if ids.len() == 1 { "a message".to_string() } else { format!("{} messages", ids.len()) },
            if ids.len() == 1 { "it" } else { "them" },
            if slug.is_empty() || slug == "inbox" { String::new() } else { format!(" --doc {slug}") },
            if ids.len() == 1 { "it" } else { "them" },
            if ids.len() == 1 { "it" } else { "them" },
        );
        match crate::relay::send(&state.db, &state.hub, &to, DeliveryKind::Deck, text).await {
            Ok(_) => {
                for id in &ids {
                    sqlx::query("UPDATE report_answers SET nudged_at = ? WHERE id = ?")
                        .bind(now)
                        .bind(id)
                        .execute(&state.db)
                        .await?;
                }
                nudged += ids.len();
            }
            Err(e) => tracing::info!(%to, error = %e, "his waiting messages: the agent still can't be reached"),
        }
    }
    Ok(nudged)
}

const NUDGE_AFTER_MS: i64 = 60_000;
pub(super) const NUDGE_WITHIN_MS: i64 = 24 * 3_600_000;

/// Retries telling agents about his waiting messages, every minute.
pub async fn nudge_ticker(state: AppState) {
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        if let Err(e) = nudge_waiting_answers(&state, now_ms()).await {
            tracing::warn!(error = %e, "telling agents about his waiting messages");
        }
    }
}
