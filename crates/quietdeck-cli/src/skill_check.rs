//! Skills, the agent instructions and the docs name `quietdeck …` commands that agents and people run as written. This
//! test checks every one against the command line's own definition, so a renamed command or flag fails here, not in an
//! agent's session (sc-9617). Adapted from Fleetlayer's skill_check.rs and skill_commands.rs (Apache-2.0, same owner).
//! Only the repo's own files: skills installed elsewhere (a person's ~/.claude/skills) aren't seen.

use std::path::{Path, PathBuf};

use clap::CommandFactory;

/// The Markdown agents and people read: every tracked-looking `.md` under the repo, but drafts and the notes of guides
/// still to write, which quote the past.
fn docs(root: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    walk(root, root, &mut out);
    out.sort();
    out
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        let rel = p.strip_prefix(root).unwrap_or(&p).to_string_lossy().into_owned();
        if p.is_dir() {
            let skip = name.starts_with('.') || ["target", "node_modules", "build", "dist"].contains(&name.as_str());
            if !skip && rel != "docs/drafts" {
                walk(root, &p, out);
            }
        } else if name.ends_with(".md") && rel != "docs/guides-to-write.md" {
            out.push(p);
        }
    }
}

/// The code in a Markdown file, line by line: lines of fenced blocks, and each `inline span`.
fn code(text: &str) -> Vec<(usize, String)> {
    let mut out = vec![];
    let mut fenced = false;
    for (i, line) in text.lines().enumerate() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        } else if fenced {
            out.push((i + 1, line.to_string()));
        } else {
            out.extend(line.split('`').skip(1).step_by(2).map(|span| (i + 1, span.to_string())));
        }
    }
    out
}

/// Words as a shell splits them, roughly: quotes group, and a comment ends the line.
fn words(s: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    for c in s.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => cur.push(c),
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                started = true;
            }
            None if c == '#' && !started => break,
            None if c.is_whitespace() => {
                if started {
                    out.push(std::mem::take(&mut cur));
                    started = false;
                }
            }
            None => {
                cur.push(c);
                started = true;
            }
        }
    }
    if started {
        out.push(cur);
    }
    out
}

/// Every `quietdeck …` invocation in a line of code, as its words after the program's name. Only where a command
/// starts: first on the line, after a separator, `--` (`claude mcp add x -- quietdeck mcp`), `sudo` or an environment
/// assignment; elsewhere `quietdeck` is a name (`docker build -t quietdeck .`, `token add quietdeck`). An ellipsis or a
/// line continuation ends the words checked.
fn invocations(line: &str) -> Vec<Vec<String>> {
    let w = words(line);
    let ends = |t: &String| matches!(t.as_str(), "|" | "||" | "&&" | ";" | ">" | "2>&1" | ")" | "…" | "..." | "\\");
    let starts = |i: usize| {
        i == 0
            || matches!(w[i - 1].as_str(), "|" | "||" | "&&" | ";" | "--" | "sudo" | "!")
            || (w[i - 1].contains('=') && !w[i - 1].starts_with('-'))
    };
    (0..w.len())
        .filter(|&i| match w[i].rsplit_once("$(") {
            Some((_, program)) => program == "quietdeck", // `$(quietdeck …)`, `TOKEN=$(quietdeck …)`
            None => w[i] == "quietdeck" && starts(i),
        })
        .map(|i| {
            let mut rest = vec![];
            for t in w[i + 1..].iter().take_while(|t| !ends(t)) {
                match t.strip_suffix(')') {
                    // The end of a `$( … )`.
                    Some(last) => {
                        rest.extend((!last.is_empty()).then(|| last.to_string()));
                        break;
                    }
                    None => rest.push(t.clone()),
                }
            }
            rest
        })
        .filter(|rest| !rest.is_empty())
        .collect()
}

/// What's wrong with `quietdeck <args>`, if anything: an unknown subcommand or flag.
fn check(args: &[String]) -> Option<String> {
    let mut cmd = crate::Cli::command();
    cmd.build();
    let mut at = &cmd;
    let mut path = vec![cmd.get_name().to_string()];
    let mut walking = true;
    let mut value_next = false;
    for a in args {
        if std::mem::take(&mut value_next) && !a.starts_with('-') {
            // The value of the flag before it (`--to triage@agents`).
            continue;
        }
        if let Some(flag) = a.strip_prefix("--") {
            let long = flag.split('=').next().unwrap_or("");
            if long.is_empty() {
                break; // `--` ends the flags.
            }
            let known = at
                .get_arguments()
                .find(|arg| arg.get_long() == Some(long) || arg.get_all_aliases().is_some_and(|al| al.contains(&long)));
            let Some(known) = known else {
                return Some(format!("`{}` has no flag --{long}", path.join(" ")));
            };
            value_next = !a.contains('=') && known.get_action().takes_values();
            continue;
        }
        if let Some(short) = a.strip_prefix('-').filter(|f| f.chars().count() == 1).and_then(|f| f.chars().next()) {
            let Some(known) = at.get_arguments().find(|arg| arg.get_short() == Some(short)) else {
                return Some(format!("`{}` has no flag -{short}", path.join(" ")));
            };
            value_next = known.get_action().takes_values();
            continue;
        }
        if !walking || a.starts_with('-') {
            continue;
        }
        if at.has_subcommands() {
            let Some(sub) = at.find_subcommand(a) else {
                return Some(format!("`{}` has no subcommand {a}", path.join(" ")));
            };
            at = sub;
            path.push(a.clone());
        } else {
            walking = false;
        }
    }
    None
}

#[test]
fn every_quietdeck_command_in_the_docs_exists() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut seen = 0;
    let mut problems = vec![];
    for file in docs(&root) {
        let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        for (n, line) in code(&text) {
            for args in invocations(&line) {
                seen += 1;
                if let Some(p) = check(&args) {
                    problems.push(format!("{}:{n}: {p}", file.strip_prefix(&root).unwrap_or(&file).display()));
                }
            }
        }
    }
    assert!(seen > 50, "found only {seen} quietdeck commands in the docs: is the search broken?");
    assert!(problems.is_empty(), "the docs name quietdeck commands that don't exist:\n{}", problems.join("\n"));
}

#[test]
fn the_check_catches_what_it_should() {
    let w = |s: &str| invocations(s).remove(0);
    assert_eq!(check(&w("quietdeck msg send --to a@b \"hi there --nope\"")), None);
    assert_eq!(check(&w("quietdeck --json sessions")), None);
    assert_eq!(check(&w("quietdeck status \"<short title>\" --progress 20   # a comment --bogus")), None);
    assert!(check(&w("quietdeck --json nosuchthing")).unwrap().contains("no subcommand nosuchthing"));
    assert!(check(&w("quietdeck msg post --to a")).unwrap().contains("no subcommand post"));
    assert!(check(&w("quietdeck msg send --too a hi")).unwrap().contains("no flag --too"));
    assert!(invocations("quietdeck-solo open").is_empty());
    assert!(invocations("docker build -f deploy/Dockerfile -t quietdeck .").is_empty());
    assert!(invocations("docker exec quietdeck quietdeck-server setup-code").is_empty());
    assert_eq!(check(&w("claude mcp add-json x -- quietdeck auth headers")), None);
    assert_eq!(check(&w("H=$(quietdeck auth headers)")), None);
    assert!(check(&w("FOO=1 quietdeck nosuchthing")).unwrap().contains("no subcommand nosuchthing"));
    assert_eq!(check(&w("quietdeck card …")), None);
    assert!(check(&w("quietdeck -x val sessions")).unwrap().contains("no flag -x"));
    assert_eq!(check(&w("quietdeck -h")), None);
    assert_eq!(code("run `quietdeck cards` then `quietdeck marks`").len(), 2);
}

#[test]
fn the_cli_parses() {
    crate::Cli::command().debug_assert();
}
