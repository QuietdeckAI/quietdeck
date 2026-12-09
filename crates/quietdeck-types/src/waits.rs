//! Entries that wait on a pull request or a Shortcut story (sc-11153). A writer names what an entry waits on with
//! `pr="owner/repo#N"` or `story="sc-N"` (several separated by spaces) on its `<Ask>`, or on the `<Session/>` or
//! `<Question/>` line under a Work entry. When the PR is merged or closed, or the story reaches Done, the deck answers
//! for the person (Done, when the Ask offers it) and tells the writer why, so the entry leaves without his click.

use garde::Validate;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::report::attr;

/// What an entry waits on, written the one way the deck compares: `owner/repo#N` (lower case) or `sc-N`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Pr(String),
    Story(String),
}

impl Target {
    /// `owner/repo#N` or its GitHub URL; `sc-N` or its Shortcut URL. Anything else is None.
    pub fn parse(s: &str) -> Option<Target> {
        let s = s.trim().trim_end_matches('/');
        let number = |n: &str| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit());
        if let Some(rest) = s.strip_prefix("https://github.com/") {
            let mut parts = rest.split('/');
            let (Some(owner), Some(repo), Some("pull"), Some(n)) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            else {
                return None;
            };
            return Target::parse(&format!("{owner}/{repo}#{n}"));
        }
        if let Some(at) = s.find("/story/") {
            let n = s[at + "/story/".len()..].split('/').next().unwrap_or_default();
            return number(n).then(|| Target::Story(format!("sc-{n}")));
        }
        if let Some(n) = s.strip_prefix("sc-").or_else(|| s.strip_prefix("SC-")) {
            return number(n).then(|| Target::Story(format!("sc-{n}")));
        }
        let (repo, n) = s.split_once('#')?;
        let (owner, name) = repo.split_once('/')?;
        let ok = |p: &str| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
        (ok(owner) && ok(name) && number(n)).then(|| Target::Pr(format!("{}#{n}", repo.to_ascii_lowercase())))
    }

    /// A pull request's: `owner/repo` and its number.
    pub fn pr(repo: &str, number: i64) -> Target {
        Target::Pr(format!("{}#{number}", repo.to_ascii_lowercase()))
    }
}

impl std::fmt::Display for Target {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Target::Pr(s) | Target::Story(s) => f.write_str(s),
        }
    }
}

/// What happened to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Happened {
    /// The pull request was merged.
    Merged,
    /// The pull request was closed without merging.
    Closed,
    /// The story reached a done state.
    Done,
}

/// `POST /report/resolve`: a PR or story an entry may wait on is finished. Whoever hears it first says so (the deck
/// hears GitHub's pull requests itself when QUIETDECK_FLEETLAYER_PR_CHANNELS is set).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Validate)]
#[serde(deny_unknown_fields)]
pub struct ReportResolve {
    /// `owner/repo#N` or its URL for a pull request (merged or closed), `sc-N` or its URL for a story (done).
    #[garde(length(min = 1, max = 300))]
    pub target: String,
    #[garde(skip)]
    pub happened: Happened,
}

/// How many entries it answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReportResolved {
    pub answered: u32,
}

/// An entry that waits on PRs or stories: the tag's key (an Ask's `id`, else its text; for a `<Session/>` or
/// `<Question/>` line, what it waits on), the Ask's text and options (none for a line), and its targets.
#[derive(Debug, Clone, PartialEq)]
pub struct Waiting {
    pub key: String,
    pub text: String,
    pub options: Vec<String>,
    pub targets: Vec<Target>,
}

/// The `<Ask>`, `<Session/>` and `<Question/>` tags that name a `pr` or a `story`, in the order they're written.
pub fn waiting(markdown: &str) -> Vec<Waiting> {
    let mut out = vec![];
    let mut rest = markdown;
    while let Some(at) = rest.find('<') {
        rest = &rest[at + 1..];
        let Some(name) = ["Ask", "Session", "Question"].into_iter().find(|n| rest.starts_with(n)) else { continue };
        let after = &rest[name.len()..];
        if !after.starts_with(|c: char| c.is_whitespace()) {
            continue;
        }
        let Some(end) = after.find('>') else { break };
        let attrs = &after[..end];
        let targets: Vec<Target> = ["pr", "story"]
            .into_iter()
            .filter_map(|a| attr(attrs, a))
            .flat_map(str::split_whitespace)
            .filter_map(Target::parse)
            .collect();
        if !targets.is_empty() {
            let line = targets.iter().map(Target::to_string).collect::<Vec<_>>().join(" ");
            out.push(if name == "Ask" {
                let body = &after[end + 1..];
                let text = body.find("</Ask>").map(|c| body[..c].trim()).unwrap_or_default().to_string();
                Waiting {
                    key: attr(attrs, "id").map(str::to_string).unwrap_or_else(|| text.clone()),
                    text,
                    options: attr(attrs, "options")
                        .unwrap_or_default()
                        .split('|')
                        .map(str::trim)
                        .filter(|o| !o.is_empty())
                        .map(str::to_string)
                        .collect(),
                    targets,
                }
            } else {
                Waiting {
                    key: format!("waits:{line}"),
                    text: format!("the entry waiting on {line}"),
                    options: vec![],
                    targets,
                }
            });
        }
        rest = &after[end..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_are_compared_one_way() {
        let pr = Some(Target::Pr("quietdeckai/quietdeck#16".into()));
        assert_eq!(Target::parse("QuietdeckAI/quietdeck#16"), pr);
        assert_eq!(Target::parse("https://github.com/QuietdeckAI/quietdeck/pull/16"), pr);
        assert_eq!(Target::parse("https://github.com/QuietdeckAI/quietdeck/pull/16/files"), pr);
        assert_eq!(Some(Target::pr("QuietdeckAI/quietdeck", 16)), pr);
        let story = Some(Target::Story("sc-11153".into()));
        assert_eq!(Target::parse("sc-11153"), story);
        assert_eq!(Target::parse("SC-11153"), story);
        assert_eq!(Target::parse("https://app.shortcut.com/docspring/story/11153/deck-a-work-entry"), story);
        for bad in ["11153", "sc-", "sc-12x", "quietdeck#16", "a/b#", "a/b#1x", "a b/c#1", "https://github.com/a/b"] {
            assert_eq!(Target::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn asks_and_work_lines_name_what_they_wait_on() {
        let md = "1. **billing has a PR waiting for your review:** #482.\n   \
                  <Question id=\"q_203\" pr=\"DocSpring/docspring#482\"/>\n   <Session name=\"billing@mac\"/>\n\
                  2. <Ask id=\"merge\" options=\"Done|Not yet\" pr=\"a/b#1 a/b#2\" story=\"sc-7\">Merge it</Ask>\n\
                  3. <Ask thread=\"19a\" options=\"Done\">No PR</Ask>\n\
                  4. <Session name=\"x@y\" story=\"https://app.shortcut.com/ds/story/9\"/>\n\
                  5. <Ask pr=\"not a pr\">Nothing it can match</Ask> <Asks pr=\"a/b#3\">";
        let w = waiting(md);
        assert_eq!(w.len(), 3);
        assert_eq!(w[0].key, "waits:docspring/docspring#482");
        assert_eq!(w[0].targets, [Target::Pr("docspring/docspring#482".into())]);
        assert!(w[0].options.is_empty());
        assert_eq!((w[1].key.as_str(), w[1].text.as_str()), ("merge", "Merge it"));
        assert_eq!(w[1].options, ["Done", "Not yet"]);
        assert_eq!(w[1].targets.iter().map(Target::to_string).collect::<Vec<_>>(), ["a/b#1", "a/b#2", "sc-7"]);
        assert_eq!(w[2].targets, [Target::Story("sc-9".into())]);
    }
}
