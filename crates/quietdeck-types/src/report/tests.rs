use super::*;

#[test]
fn items_are_the_top_level_list_entries() {
    let md =
        "# Needs you\n\n1. **a:** one\n   <Ask id=\"x\">Q?</Ask>\n\n2. **b:** two\n\nText.\n\n## FYI\n\n- c\n  more\n";
    assert_eq!(items(md), vec!["1. **a:** one\n   <Ask id=\"x\">Q?</Ask>", "2. **b:** two", "- c\n  more"]);
}

#[test]
fn session_lines_name_the_sessions_entries_are_about() {
    let md = "1. **`mobile` asks:** which provider?\n   <Question id=\"q_4\"/>\n   <Session name=\"mobile@agents\"/>\n\
              2. **`ds infra`:** a plan.\n    <Session name=\" ds infra@nathans-mac \" />\n\
              3. again\n   <Session name=\"mobile@agents\"></Session>\n<Sessions name=\"x@y\"/> <Session name=\"no node\"/>";
    assert_eq!(session_names(md), ["mobile@agents", "ds infra@nathans-mac"]);
    assert!(session_names("<Ask id=\"x\" session=\"a@b\">Old</Ask>").is_empty(), "only <Session> lines count");
}

#[test]
fn a_flush_default_after_a_numbered_item_moves_inside_it() {
    let written = "# Inbox\n\n1. **Sentry:** a new error.\n\n<Default id=\"s\" cards=\"c_1\">Forward</Default>\n\n\
                   10. **Renovate:** two PRs.\n<Default cards=\"c_2\">Archive</Default>\n";
    let fixed = item_defaults_indented(written);
    assert_eq!(
        fixed,
        "# Inbox\n\n1. **Sentry:** a new error.\n   <Default id=\"s\" cards=\"c_1\">Forward</Default>\n\n\
         10. **Renovate:** two PRs.\n    <Default cards=\"c_2\">Archive</Default>\n"
    );
    assert_eq!(item_defaults_indented(&fixed), fixed, "running it again changes nothing");
}

#[test]
fn a_flush_default_after_a_lone_bullet_moves_inside_it() {
    // Triage's report 28 (28 Nov 2026): each bullet's Default flush left with a blank line above.
    let written = "# Inbox\n\n- **main is red:** CI failed.\n\n<Default id=\"ci\" cards=\"c_441\">Forward</Default>\n\n\
                   - **Talira:** three issues.\n  more.\n\n<Default cards=\"c_442\">Forward</Default>\n\n\
                   # Archive\n\n- one\n\n<Default id=\"archive-all\" cards=\"c_3\">Archive all</Default>\n";
    let fixed = item_defaults_indented(written);
    assert_eq!(
        fixed,
        "# Inbox\n\n- **main is red:** CI failed.\n  <Default id=\"ci\" cards=\"c_441\">Forward</Default>\n\n\
         - **Talira:** three issues.\n  more.\n  <Default cards=\"c_442\">Forward</Default>\n\n\
         # Archive\n\n- one\n\n<Default id=\"archive-all\" cards=\"c_3\">Archive all</Default>\n"
    );
    assert_eq!(item_defaults_indented(&fixed), fixed, "running it again changes nothing");
    // After an item that has its own Default, the next lone bullet's flush Default is its own too.
    let next = "- a\n  <Default cards=\"c_1\">x</Default>\n\n- b\n\n<Default cards=\"c_2\">y</Default>\n";
    assert_eq!(
        item_defaults_indented(next),
        "- a\n  <Default cards=\"c_1\">x</Default>\n\n- b\n  <Default cards=\"c_2\">y</Default>\n"
    );
}

#[test]
fn tab_names_go_in_backticks() {
    let tabs = vec!["ci".to_string(), "talira".to_string(), "talira infra".to_string()];
    assert_eq!(
        tabs_in_backticks("Forward to the ci tab. The talira infra tab owns it; `the ci tab` stays.", &tabs),
        "Forward to `ci`. `talira infra` owns it; `the ci tab` stays."
    );
    assert_eq!(tabs_in_backticks("the circle tab", &tabs), "the circle tab");
}

#[test]
fn group_defaults_and_ones_already_inside_items_are_left_alone() {
    let right = "1. **One:** text.\n   <Default cards=\"c_1\">Archive</Default>\n2. **Two:** text.\n   more text.\n   \
                 <Default cards=\"c_2\">Archive</Default>\n\n## Archiving\n\n- a\n- b\n\n\
                 <Default id=\"archive-all\" cards=\"c_3 c_4\">Archive all</Default>\n";
    assert_eq!(item_defaults_indented(right), right);
    // After a heading or a paragraph that closed the numbered list, a flush Default stays a group's.
    let after = "1. **One:** text.\n   <Default cards=\"c_1\">Archive</Default>\n\nSome words.\n\n\
                 <Default cards=\"c_5\">Keep in inbox</Default>\n";
    assert_eq!(item_defaults_indented(after), after);
    // A numbered item with its own Default, then a group's after the list.
    let group = "1. **One:** text.\n   <Default cards=\"c_1\">Archive</Default>\n\n\
                 <Default id=\"keep\" cards=\"c_6 c_7\">Keep in inbox</Default>\n";
    assert_eq!(item_defaults_indented(group), group);
}

#[test]
fn the_fyi_part_is_cleared_and_everything_else_stays() {
    let md = "# Needs you\n\n1. **enterprise:** PR #12 waits for review.\n\n## FYI\n\n- `ci` finished: green.\n\
              - `docs` shipped the guide\n  with screenshots.\n\nKept text.\n\n# Later\n\n- stays\n";
    assert_eq!(
        fyi_cleared(md).unwrap(),
        "# Needs you\n\n1. **enterprise:** PR #12 waits for review.\n\n## FYI\n\nKept text.\n\n# Later\n\n- stays\n"
    );
    assert_eq!(fyi_cleared("# Needs you\n\n- a\n"), None);
    // Nothing left under it: the heading goes too.
    assert_eq!(
        fyi_cleared("# Needs you\n\n1. a\n\n## FYI\n\n- `ci` finished.\n\n# Later\n\n- stays\n").unwrap(),
        "# Needs you\n\n1. a\n\n# Later\n\n- stays\n"
    );
    assert_eq!(fyi_cleared("# Needs you\n\n1. a\n\n# FYI\n\n- done\n- also\n").unwrap(), "# Needs you\n\n1. a\n");
    assert_eq!(fyi_cleared("# FYI\n\nNothing new.\n"), None);
}

#[test]
fn asks_are_keyed_and_question_panels_have_no_options() {
    let md = "<Ask id=\"me\" options=\"Yes|No\">Was this you?</Ask>\n<Ask id=\"budget\">How much?</Ask>\n\
              <Ask>What next?</Ask>\n<Asking>not a tag</Asking>";
    assert_eq!(
        ask_keys(md),
        vec![("me".to_string(), false), ("budget".to_string(), true), ("What next?".to_string(), true)]
    );
}

#[test]
fn defaults_name_their_cards() {
    let md = "1. Ads\n   - <Default cards=\"c_1 c_2\">forward, then archive</Default>\n\
              2. QuickBooks <Default id=\"qb\" cards=\"7,c_3\">task, then archive</Default>\n\
              <Ask id=\"me\" options=\"Yes|No\">Was this you?</Ask>\n<Default cards=\"x9\">a</Default>";
    let (ids, bad) = default_cards(md);
    assert_eq!(ids, vec![1, 2, 3, 7]);
    assert_eq!(bad, vec!["line 5: \"x9\" isn't a card ID (c_12)".to_string()]);
    assert_eq!(default_cards("<Default>x</Default>").1, vec!["line 1: a <Default> has no cards=\"…\"".to_string()]);
    assert_eq!(default_cards("# A\n\n<Default>x</Default>").1[0], "line 3: a <Default> has no cards=\"…\"");
    assert_eq!(
        default_cards("<Default id=\"a\" cards=\"\">x</Default>").1,
        vec!["line 1: a <Default>'s cards=\"…\" is empty".to_string()]
    );
    assert_eq!(
        default_cards("<Default cards=\" , \">x</Default>").1,
        vec!["line 1: a <Default>'s cards=\"…\" is empty".to_string()]
    );
}

#[test]
fn a_reply_answers_a_change() {
    let at = Timestamp::UNIX_EPOCH;
    let answer = |id, version, control: &str, kind| ReportAnswer {
        id,
        report_version: version,
        control: control.into(),
        kind,
        about: String::new(),
        value: String::new(),
        answered_at: at,
        picked_up: true,
        cards: None,
        delivery: None,
    };
    let answers = vec![
        answer(1, 3, "a", AnswerKind::Change),
        answer(2, 3, "b", AnswerKind::Change),
        answer(3, 3, "a", AnswerKind::Reply),
        answer(4, 3, "c", AnswerKind::Reply),
        answer(5, 3, "c", AnswerKind::Change),
        answer(6, 2, "d", AnswerKind::Change),
    ];
    let waiting = changes_waiting(&answers, 3);
    // "a" was answered; "b" wasn't; "c"'s reply came before its change; "d" was on an older version.
    assert_eq!(waiting, ["b", "c"].into_iter().collect());
    assert!(changes_waiting(&answers, 4).is_empty());
}

#[test]
fn changed_defaults_are_named() {
    let old = "<Default cards=\"c_1 c_2\">Forward to ads</Default>\n<Default cards=\"c_3\">Archive</Default>";
    assert_eq!(defaults_changed(old, old), None);
    assert_eq!(defaults_changed(old, &format!("# New heading\n{old}")), None, "text outside defaults");
    let new = "<Default cards=\"c_1 c_2\">Forward to ads, then archive</Default>\n\
               <Default cards=\"c_3\">Archive</Default>\n<Default cards=\"c_4\">Reply</Default>";
    let (cards, line) = defaults_changed(old, new).unwrap();
    assert_eq!(cards, vec![1, 2, 4]);
    assert_eq!(line, "New: Reply (c_4); changed: Forward to ads, then archive (c_1, c_2)");
    let titled =
        format!("{old}\n2. **Acme: invoice overdue.** They ask by Friday.\n   <Default cards=\"c_9\">Pay it</Default>");
    assert_eq!(defaults_changed(old, &titled).unwrap().1, "New: Acme: invoice overdue → Pay it (c_9)");
    let joined = "<Default cards=\"c_1 c_2 c_5\">Forward to ads</Default>\n<Default cards=\"c_3\">Archive</Default>";
    assert_eq!(defaults_changed(old, joined).unwrap().0, vec![1, 2, 5]);
}
