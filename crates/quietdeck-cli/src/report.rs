//! `quietdeck report …`: the agent's document (the Inbox's report, Work and the rest), read and written.

use clap::Subcommand;
use quietdeck_types::report::{Report, ReportAnswer, ReportReply, ReportSet};
use quietdeck_types::waits::{Happened, ReportResolve, ReportResolved};

use crate::client::Client;
use crate::{doc_query, print, read_arg, read_file_arg};

#[derive(Subcommand)]
pub enum ReportCommand {
    /// The current report: its version, its text and the person's answers on it.
    Show {
        /// Print only the report's text, exactly as stored, so it can be saved, edited and passed to `report set`.
        /// The version to pass as --base goes to stderr.
        #[arg(long)]
        markdown: bool,
        /// An earlier version of the report's text instead of the current one, to put back what a broken edit took
        /// out. The deck keeps every version from the last 48 hours, and at least the last 200.
        #[arg(long)]
        version: Option<i64>,
    },
    /// Mark the report done: nothing on it waits for the person any more (they archived the last emails themselves,
    /// or everything is handled), so the Inbox says "All done." until you edit it or start the next report. Refused
    /// while a card still waits.
    Done,
    /// Replace the report's text with a file's (`-` reads stdin). Edit the text `report show --markdown` printed and
    /// pass its version as --base, so you never overwrite an edit you didn't see. It lists any open card that no <Default>
    /// names. An edit that takes out more than 60% of a document of 20 lines or more, or every section heading, is
    /// refused unless you pass --allow-shrink.
    Set {
        file: String,
        #[arg(long)]
        base: Option<i64>,
        /// Start a new report: everything on the current one is approved or handled.
        #[arg(long)]
        new: bool,
        /// What this edit changes, in a line, for the toast the person sees ("New: CI failure on web (c_67)"). Left
        /// out, the deck works one out from the defaults that changed.
        #[arg(long)]
        change: Option<String>,
        /// You mean to take out most of the document (more than 60% of its lines, or every heading): replace it
        /// anyway. Without it the deck refuses such an edit, since it's usually a broken edit script.
        #[arg(long)]
        allow_shrink: bool,
    },
    /// Answers you haven't had yet (they normally arrive as messages); taking them marks them.
    Answers,
    /// A pull request was merged (or closed, with --closed) or a story reached Done: every Inbox or Work entry that
    /// waits on it (`pr="owner/repo#N"` or `story="sc-N"` on its <Ask>, <Session/> or <Question/>) is answered for
    /// the person, and its writer is told why, so the entry leaves without his click. The deck hears GitHub's pull
    /// requests itself where it's set up to; a story's Done comes from whoever sees it.
    Resolve {
        /// `owner/repo#N` or the PR's URL; `sc-N` or the story's URL.
        target: String,
        /// The pull request was closed without merging.
        #[arg(long)]
        closed: bool,
    },
    /// Answer the person in a default's thread, which the Inbox shows under the default: what you did about his
    /// change, or a question. `to` is the [key] his message carried (`cards:c_12`, `archive-all`) or a card (`c_12`).
    Reply {
        to: String,
        /// The text (or - for stdin).
        text: String,
    },
}

pub async fn run(doc: &Option<String>, command: ReportCommand, json: bool) -> anyhow::Result<()> {
    let c = Client::connect().await?;
    let q = doc_query(doc);
    match command {
        ReportCommand::Show { markdown, version } => {
            let query: Vec<(&str, String)> = version.map(|v| ("version", v.to_string())).into_iter().collect();
            let r: Option<Report> = c.get(&format!("/api/report{q}"), &query).await?;
            // A deck from before versions were kept ignores `version` and answers the current text.
            if let (Some(want), Some(r)) = (version, &r)
                && r.version != want
            {
                anyhow::bail!("the deck answered v{} for v{want}: it's too old to keep earlier versions", r.version);
            }
            if markdown {
                let Some(r) = r else { anyhow::bail!("no report yet: write one with `quietdeck report set <file>`") };
                eprintln!("Report {} version {} (pass --base {} to `report set`)", r.id, r.version, r.version);
                print!("{}", r.markdown);
                return Ok(());
            }
            print::out(json, &r, |r| print::report(r.as_ref()))
        }
        ReportCommand::Done => {
            let r: serde_json::Value = c.post(&format!("/api/report/done{q}"), &serde_json::json!({})).await?;
            print::out(json, &r, |_| "Report done: the Inbox says \"All done.\"".to_string())
        }
        ReportCommand::Set { file, base, new, change, allow_shrink } => {
            let req = ReportSet { markdown: read_file_arg(&file)?, base, new, change, allow_shrink };
            let r: Report = c.post(&format!("/api/report{q}"), &req).await?;
            print::out(json, &r, print::report_saved)
        }
        ReportCommand::Reply { to, text } => {
            let req = ReportReply { to, text: read_arg(&text)? };
            let r: Report = c.post(&format!("/api/report/replies{q}"), &req).await?;
            print::out(json, &r, |_| "Replied in the thread.".to_string())
        }
        ReportCommand::Resolve { target, closed } => {
            let story = target.trim().to_ascii_lowercase().starts_with("sc-") || target.contains("/story/");
            let happened = match (story, closed) {
                (true, false) => Happened::Done,
                (true, true) => anyhow::bail!("a story is done, not closed: leave out --closed"),
                (false, closed) => {
                    if closed {
                        Happened::Closed
                    } else {
                        Happened::Merged
                    }
                }
            };
            let r: ReportResolved =
                c.post("/api/report/resolve", &ReportResolve { target: target.clone(), happened }).await?;
            print::out(json, &r, |r| match r.answered {
                0 => format!("Nothing on the Inbox or Work waits on {target}."),
                1 => format!("Answered the entry waiting on {target}; its writer is told."),
                n => format!("Answered {n} entries waiting on {target}; their writers are told."),
            })
        }
        ReportCommand::Answers => {
            let r: Vec<ReportAnswer> = c.post(&format!("/api/report/answers/take{q}"), &serde_json::json!({})).await?;
            print::out(json, &r, |r| print::report_answers(r))
        }
    }
}
