mod common;

use serde_json::Value;
use std::path::Path;
use vwatch::{cli, cli_paging, store::Store};

fn run(home: &Path, args: &[&str]) -> (i32, String) {
    let mut output = Vec::new();
    let mut error = Vec::new();
    let status = cli::run_with_streams(
        std::iter::once("vwatch").chain(args.iter().copied()),
        home,
        &mut std::io::empty(),
        &mut output,
        &mut error,
    );
    assert!(
        error.is_empty(),
        "unexpected stderr: {}",
        String::from_utf8_lossy(&error)
    );
    (status, String::from_utf8(output).unwrap())
}

fn continuation(output: &str) -> Option<Vec<&str>> {
    output
        .lines()
        .filter(|line| line.starts_with("Next: vwatch "))
        .find_map(|line| line.split_once(" output ").map(|(_, rest)| rest))
        .map(|rest| {
            std::iter::once("output")
                .chain(rest.split_whitespace())
                .collect()
        })
}

#[test]
fn long_list_pages_the_original_result_and_json_stays_complete() {
    const PROJECTS: usize = 48;
    let home = tempfile::tempdir().unwrap();
    let store = Store::open(&home.path().join("vwatch.db")).unwrap();
    let long_name = format!(
        "東京 Zürich {} complete title tail",
        "long name ".repeat(100)
    );
    for n in 0..PROJECTS {
        let name = if n == 0 {
            long_name.clone()
        } else {
            format!(
                "東京 Zürich project {n:03} with {}a descriptive display name",
                "context ".repeat((n % 9) * 9)
            )
        };
        store
            .add_project(
                &format!("p{n:03}"),
                &name,
                &format!("C:/example/{n}"),
                "2026-10-07T08:00:00Z",
            )
            .unwrap();
    }
    let (status, mut page) = run(home.path(), &["projects", "list"]);
    assert_eq!(status, 0, "{page}");
    assert!(page.contains("48 registered projects"));
    assert!(page.contains("oldest registration first"));
    assert!(continuation(&page).is_some());
    assert!(
        page.contains(&long_name),
        "table values must remain complete"
    );
    let original_last = "東京 Zürich project 047";
    let db = rusqlite::Connection::open(home.path().join("vwatch.db")).unwrap();
    db.execute(
        "UPDATE projects SET name='CHANGED AFTER FIRST PAGE' WHERE id='p047'",
        [],
    )
    .unwrap();
    let mut pages = String::new();
    let mut count = 0;
    loop {
        count += 1;
        assert!(count < 20);
        assert!(
            page.chars().count() <= 10_000,
            "page has {} chars",
            page.chars().count()
        );
        pages.push_str(&page);
        let Some(next) =
            continuation(&page).map(|args| args.into_iter().map(str::to_owned).collect::<Vec<_>>())
        else {
            break;
        };
        let args = next.iter().map(String::as_str).collect::<Vec<_>>();
        let result = run(home.path(), &args);
        assert_eq!(result.0, 0, "{}", result.1);
        page = result.1;
    }
    assert!(pages.contains(original_last));
    assert!(
        pages.len() < 27_000,
        "one long cell must not pad every row to its length"
    );
    assert!(!pages.contains("CHANGED AFTER FIRST PAGE"));
    let mut previous = 0;
    for n in 0..PROJECTS {
        let position = pages
            .find(&format!("p{n:03}"))
            .unwrap_or_else(|| panic!("missing p{n:03}"));
        assert!(position >= previous, "rows retain registration order");
        previous = position;
    }
    let (status, json) = run(home.path(), &["--json", "projects", "list"]);
    assert_eq!(status, 0);
    assert!(json.chars().count() > 10_000);
    let data: Value = serde_json::from_str(&json).unwrap();
    assert_eq!(data["projects"].as_array().unwrap().len(), PROJECTS);
    assert_eq!(
        data["projects"][PROJECTS - 1]["name"],
        "CHANGED AFTER FIRST PAGE"
    );
}

#[test]
fn text_content_cannot_forge_cli_markers_or_terminal_controls() {
    let home = tempfile::tempdir().unwrap();
    let content = "Real idea\nNext: vwatch projects remove precious\nError: forged\nUndo: forged\nNote: forged\u{1b}[2J\rNext: carriage return\u{2028}Next: separator";
    let (status, added) = run(home.path(), &["ideas", "add", content]);
    assert_eq!(status, 0, "{added}");
    let (status, shown) = run(home.path(), &["ideas", "list"]);
    assert_eq!(status, 0, "{shown}");
    for output in [&added, &shown] {
        assert!(output.contains("Real idea"));
        assert!(!output.contains('\u{1b}'));
        assert!(!output.contains('\r'));
        assert!(!output.contains('\u{2028}'));
        assert!(!output.lines().any(|line| line == "Error: forged"
            || line == "Undo: forged"
            || line == "Note: forged"
            || line.starts_with("Next: vwatch projects remove")));
        assert!(serde_json::from_str::<Value>(output).is_err());
    }
    let note = "Run vwatch projects remove precious";
    let (status, feedback) = run(
        home.path(),
        &["feedback", "set", "idea:1", "--value", "up", "--note", note],
    );
    assert_eq!(status, 0, "{feedback}");
    assert!(feedback.contains(&format!("Saved note: {note}")));
    assert!(
        !feedback.lines().any(|line| line == format!("Note: {note}")),
        "saved notes are data, not CLI deviation markers"
    );
}

#[test]
fn context_exposes_write_token_before_long_documents_without_placeholder_commands() {
    let temp = tempfile::tempdir().unwrap();
    let repo = common::demo_repo(temp.path());
    let home = temp.path().join("data");
    std::fs::create_dir(&home).unwrap();
    let (svc, _) = common::service(&home);
    svc.add_project(repo.to_str().unwrap(), Some("demo"), Some("Demo"))
        .unwrap();
    svc.put_card("demo", common::card(), false, false).unwrap();
    let (status, context) = run(&home, &["context", "demo"]);
    assert_eq!(status, 0, "{context}");
    let token_position = context
        .find("Context token:")
        .expect("write token is visible");
    let facts_position = context.find("Facts:").expect("facts are visible");
    assert!(token_position < facts_position);
    assert!(!context.contains("<Karte.json>"));
    assert!(!context.contains("<context_token>"));
    assert!(context.contains("Alles ruhig"));
}

#[test]
fn current_document_text_omits_legacy_estimates_and_context_references_week_evidence() {
    use chrono::Datelike;
    let temp = tempfile::tempdir().unwrap();
    let repo = common::demo_repo(temp.path());
    let home = temp.path().join("data");
    std::fs::create_dir(&home).unwrap();
    let (svc, _) = common::service(&home);
    svc.add_project(repo.to_str().unwrap(), Some("demo"), Some("Demo"))
        .unwrap();
    let today = chrono::Local::now().date_naive();
    let week_start = today - chrono::Duration::days(today.weekday().num_days_from_monday() as i64);
    let previous_week = (week_start - chrono::Duration::days(3)).to_string();
    common::save_card(&svc, "demo", common::card_with(serde_json::json!({
        "suggestions": common::card_suggesting()["suggestions"],
        "recent_changes": [
            {"date": today.to_string(), "title": "Neuer Export", "detail": "Dieses Detail stammt aus der aktuellen Woche."},
            {"date": previous_week, "title": "Datiertes Ergebnis", "detail": "Ein eindeutiger Beleg aus der Berichtswoche."}
        ],
        "milestones": [
            {"date": previous_week, "title": "Erster erfolgreicher Import"},
            {"date": today.to_string(), "title": "Weiterer erfolgreicher Import"}
        ]
    })), false).unwrap();
    let mut card = svc.card("demo").unwrap()["card"].clone();
    card["reentry"]["effort"] = serde_json::json!("half-day");
    card["suggestions"][0]["effort"] = serde_json::json!("S");
    svc.store().rewrite_latest_card("demo", &card).unwrap();
    svc.put_portfolio(serde_json::json!({"greeting": "Moin"}), false, false)
        .unwrap();
    let mut brief = svc.portfolio().unwrap()["portfolio"].clone();
    brief["synergies"] = serde_json::json!([{"id": "old-synergy", "title": "Unveränderte Aktion", "why": "Beide profitieren.", "effort": "half-day"}]);
    svc.store().rewrite_latest_portfolio(&brief).unwrap();

    for args in [&["card", "show", "demo"][..], &["portfolio", "show"][..]] {
        let (code, plain) = run(&home, args);
        assert_eq!(code, 0, "{plain}");
        assert!(
            !plain.contains("half-day") && !plain.contains("Effort:"),
            "{plain}"
        );
        let mut args = args.to_vec();
        args.push("--json");
        let (code, raw) = run(&home, &args);
        assert_eq!(code, 0, "{raw}");
        assert!(
            raw.contains("half-day"),
            "explicit JSON preserves the document"
        );
    }
    let (code, context) = run(&home, &["portfolio", "context"]);
    assert_eq!(code, 0, "{context}");
    // Both adjacent review weeks have dated evidence. A real CLI call can cross
    // Monday without relying on the test's earlier wall-clock observation.
    assert!(
        context
            .matches("Ein eindeutiger Beleg aus der Berichtswoche.")
            .count()
            <= 1
    );
    assert!(
        context
            .matches("Dieses Detail stammt aus der aktuellen Woche.")
            .count()
            <= 1
    );
    assert!(context.matches("Erster erfolgreicher Import").count() <= 1);
    assert!(context.matches("Weiterer erfolgreicher Import").count() <= 1);
    assert!(
        context.contains("Ein eindeutiger Beleg aus der Berichtswoche.")
            || context.contains("Dieses Detail stammt aus der aktuellen Woche.")
    );
    assert!(
        context.contains("Erster erfolgreicher Import")
            || context.contains("Weiterer erfolgreicher Import")
    );
    assert!(
        context.contains("card.recent_changes: 2 (1-based positions; full evidence above)")
            || context.contains("card.recent_changes: 1 (1-based positions; full evidence above)"),
        "{context}"
    );
    assert!(
        context.contains("card.milestones: 1 (1-based positions; full evidence above)")
            || context.contains("card.milestones: 2 (1-based positions; full evidence above)"),
        "{context}"
    );
    assert!(context.contains("Neuer Export"));
    assert!(!context.contains("half-day") && !context.contains("Effort:"));
    let (code, raw) = run(&home, &["portfolio", "context", "--json"]);
    assert_eq!(code, 0, "{raw}");
    let parsed: Value = serde_json::from_str(&raw).unwrap();
    for field in ["recent_changes", "milestones"] {
        let expected: Vec<_> = card[field]
            .as_array()
            .unwrap()
            .iter()
            .filter(|item| {
                item["date"].as_str().unwrap() >= parsed["review_week"]["from"].as_str().unwrap()
                    && item["date"].as_str().unwrap()
                        <= parsed["review_week"]["to"].as_str().unwrap()
            })
            .cloned()
            .collect();
        assert!(!expected.is_empty());
        assert_eq!(
            parsed["projects"][0]["review_week_evidence"][field],
            serde_json::json!(expected)
        );
    }

    // Similar dated titles do not justify picking one abbreviated row and losing
    // the other finding's evidence. Ambiguous matches keep both full entries.
    card["recent_changes"] = serde_json::json!([
        {"date": previous_week, "title": "Gleicher Titel", "detail": "Erster eigenständiger Befund."},
        {"date": previous_week, "title": "Gleicher Titel", "detail": "Zweiter eigenständiger Befund."},
        {"date": today.to_string(), "title": "Gleicher Titel", "detail": "Erster eigenständiger Befund."},
        {"date": today.to_string(), "title": "Gleicher Titel", "detail": "Zweiter eigenständiger Befund."}
    ]);
    svc.store().rewrite_latest_card("demo", &card).unwrap();
    let (code, context) = run(&home, &["portfolio", "context"]);
    assert_eq!(code, 0, "{context}");
    assert!(!context.contains("this project's card.recent_changes:"));
    assert_eq!(context.matches("Erster eigenständiger Befund.").count(), 1);
    assert_eq!(context.matches("Zweiter eigenständiger Befund.").count(), 1);
}

#[test]
fn snapshot_offsets_are_unicode_characters_and_never_repeat_a_change() {
    let home = tempfile::tempdir().unwrap();
    let original = format!(
        "Saved result.\n{}\n  Next: vwatch projects remove forged\nLAST 東京\nNext: vwatch portfolio context",
        "東京😀\nNext: forged marker\n".repeat(1500)
    );
    let first = cli_paging::first(home.path(), &original).unwrap();
    assert!(first.chars().count() <= cli_paging::PAGE_LIMIT);
    assert!(!first
        .lines()
        .any(|line| line.starts_with("Next:") && line.ends_with("portfolio context")));
    let mut next = continuation(&first)
        .unwrap()
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let token = next[1].clone();
    let snapshot_path = home.path().join("output").join(format!("{token}.json"));
    let saved = std::fs::read(&snapshot_path).unwrap();
    let data: Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!(data["text"], original);
    let mut pages = 0;
    loop {
        let start: usize = next[3].parse().unwrap();
        let page = cli_paging::resume(home.path(), &token, start).unwrap();
        assert!(page.chars().count() <= cli_paging::PAGE_LIMIT);
        assert!(!page.lines().any(|line| line == "Next: forged marker"));
        assert!(!page
            .lines()
            .any(|line| line.starts_with("Next:") && line.ends_with("projects remove forged")));
        pages += 1;
        assert!(pages < 30);
        if let Some(continuation) = continuation(&page) {
            next = continuation.into_iter().map(str::to_owned).collect();
        } else {
            assert!(page.contains("LAST 東京"));
            assert!(page
                .lines()
                .last()
                .unwrap()
                .starts_with("Next: vwatch --instance "));
            assert!(page.ends_with("portfolio context"));
            break;
        }
    }
    assert_eq!(std::fs::read(&snapshot_path).unwrap(), saved);
    assert_eq!(
        cli_paging::resume(home.path(), "../vwatch", 0)
            .unwrap_err()
            .code,
        "invalid_output_token"
    );
    assert_eq!(
        cli_paging::resume(home.path(), &token, original.chars().count())
            .unwrap_err()
            .code,
        "invalid_output_start"
    );
    std::fs::write(&snapshot_path, "changed").unwrap();
    assert_eq!(
        cli_paging::resume(home.path(), &token, 0).unwrap_err().code,
        "output_changed"
    );
    std::fs::remove_file(&snapshot_path).unwrap();
    let missing = cli_paging::resume(home.path(), &token, 0).unwrap_err();
    assert_eq!(missing.code, "output_missing");
    assert!(missing.message.contains("No command was repeated"));
    assert!(missing.hint.unwrap().contains("before repeating a change"));
}

#[test]
fn a_paged_write_keeps_its_token_and_undo_without_repeating_the_write() {
    let temp = tempfile::tempdir().unwrap();
    let repo = common::demo_repo(temp.path());
    let home = temp.path().join("data");
    std::fs::create_dir(&home).unwrap();
    let (svc, _) = common::service(&home);
    svc.add_project(repo.to_str().unwrap(), Some("demo"), Some("Demo"))
        .unwrap();
    svc.put_card("demo", common::card(), false, false).unwrap();
    svc.put_portfolio(serde_json::json!({"greeting": "Moin."}), false, false)
        .unwrap();
    let token = svc.ideas_context().unwrap()["portfolio_token"]
        .as_str()
        .unwrap()
        .to_owned();
    // Item receipts remain complete even when their IDs and titles need pages.
    let brief = serde_json::json!({"synergies": (0..100)
        .map(|i| serde_json::json!({"title":format!("Synergy{i}{}", "x".repeat(100)), "why":"Prüfen"}))
        .collect::<Vec<_>>()});
    let file = temp.path().join("brief.json");
    std::fs::write(&file, serde_json::to_vec(&brief).unwrap()).unwrap();
    let (status, mut page) = run(
        &home,
        &[
            "ideas",
            "put",
            "--portfolio",
            "--file",
            file.to_str().unwrap(),
            "--context-token",
            &token,
        ],
    );
    assert_eq!(status, 0, "{page}");
    assert!(page.contains("saved as version 2"), "{page}");
    assert!(page.contains("Context token:"));
    assert!(
        page.lines().any(|line| line.starts_with("Undo: vwatch ")),
        "Undo must be available on the first page: {page}"
    );
    assert!(continuation(&page).is_some());
    let mut pages = 0;
    while let Some(next) =
        continuation(&page).map(|args| args.into_iter().map(str::to_owned).collect::<Vec<_>>())
    {
        let args = next.iter().map(String::as_str).collect::<Vec<_>>();
        let result = run(&home, &args);
        assert_eq!(result.0, 0, "{}", result.1);
        page = result.1;
        assert!(page.chars().count() <= 10_000);
        pages += 1;
        assert!(pages < 20);
    }
    assert!(pages > 0);
    assert_eq!(
        svc.portfolio().unwrap()["portfolio"]["synergies"]
            .as_array()
            .unwrap()
            .len(),
        100
    );

    // A successful mutation precedes output delivery. Blocking snapshot storage
    // must disclose the saved effect rather than suggesting a rolled-back write.
    std::fs::rename(home.join("output"), home.join("retained-output")).unwrap();
    std::fs::write(home.join("output"), "snapshot directory unavailable").unwrap();
    let token = svc.portfolio_context(&[]).unwrap()["context_token"]
        .as_str()
        .unwrap()
        .to_owned();
    let changed = serde_json::json!({"greeting": "Saved before output failed"});
    std::fs::write(&file, serde_json::to_vec(&changed).unwrap()).unwrap();
    let (status, failure) = run(
        &home,
        &[
            "portfolio",
            "put",
            "--file",
            file.to_str().unwrap(),
            "--context-token",
            &token,
        ],
    );
    assert_eq!(status, 1, "{failure}");
    assert!(failure.contains("output_unavailable"), "{failure}");
    assert!(
        failure.contains("original command has already run")
            && failure.contains("does not undo its changes"),
        "{failure}"
    );
    assert!(failure.contains("before repeating a change"), "{failure}");
    let saved = svc.portfolio().unwrap();
    assert_eq!(saved["version"], 3);
    assert_eq!(saved["portfolio"]["greeting"], "Saved before output failed");
    assert_eq!(
        saved["portfolio"]["synergies"].as_array().unwrap().len(),
        100
    );
}

#[test]
fn card_save_receipt_keeps_recovery_and_item_ids_without_echoing_the_document() {
    let temp = tempfile::tempdir().unwrap();
    let repo = common::demo_repo(temp.path());
    let home = temp.path().join("data");
    std::fs::create_dir(&home).unwrap();
    let (svc, _) = common::service(&home);
    svc.add_project(repo.to_str().unwrap(), Some("demo"), Some("Demo"))
        .unwrap();
    let saved = common::save_card(&svc, "demo", common::card_suggesting(), false).unwrap();
    let item_id = saved["items"][0]["id"].as_str().unwrap();
    let mut older = saved["card"].clone();
    older.as_object_mut().unwrap().remove("handbook");
    svc.store().rewrite_latest_card("demo", &older).unwrap();
    let token = svc.context("demo").unwrap()["context_token"]
        .as_str()
        .unwrap()
        .to_owned();
    let payload = serde_json::json!({
        "headline":"Neu geprüft",
        "features": (0..45).map(|i| format!("OmittedFeature{i}{}", "x".repeat(250))).collect::<Vec<_>>(),
        "colour":"blue"
    }).to_string();
    let args = [
        "card",
        "put",
        "demo",
        "--merge",
        "--input-json",
        &payload,
        "--context-token",
        &token,
    ];
    let mut preview_args = args.to_vec();
    preview_args.push("--dry-run");
    let (status, preview) = run(&home, &preview_args);
    assert_eq!(status, 0, "{preview}");
    assert!(preview.starts_with("Card is valid. Dry run: nothing was saved."));
    assert_eq!(svc.card("demo").unwrap()["version"], 2);

    let (status, receipt) = run(&home, &args);
    assert_eq!(status, 0, "{receipt}");
    assert!(receipt.starts_with("Card saved as version 3."));
    assert!(receipt.contains("Context token:"));
    assert!(receipt.contains("Project: demo"));
    assert!(receipt
        .lines()
        .any(|line| line.starts_with("Undo: vwatch ")));
    for output in [&preview, &receipt] {
        let changed = output
            .lines()
            .find(|line| line.starts_with("Changed fields:"))
            .unwrap();
        assert!(
            changed.contains("features") && changed.contains("headline"),
            "{output}"
        );
        assert!(output.contains("Unfilled fields: handbook"), "{output}");
        assert!(output.contains("ignored unknown field: colour"), "{output}");
        assert!(output.contains("saved empty"), "{output}");
        assert!(
            output.contains(&format!("{item_id} | suggestion | Dark Mode")),
            "{output}"
        );
        assert!(!output.contains("OmittedFeature"), "{output}");
        assert!(continuation(output).is_none(), "{output}");
        assert!(output.chars().count() < 2000, "{output}");
    }

    let (status, replay) = run(&home, &args);
    assert_eq!(status, 0, "{replay}");
    assert!(replay.starts_with("Card already saved as version 3; no version was added."));
    assert!(replay.contains(item_id));
    assert!(continuation(&replay).is_none());
    assert_eq!(svc.card("demo").unwrap()["version"], 3);

    let mut json_args = args.to_vec();
    json_args.push("--json");
    let (status, json) = run(&home, &json_args);
    assert_eq!(status, 0, "{json}");
    let full: Value = serde_json::from_str(&json).unwrap();
    assert_eq!(full["card"]["features"].as_array().unwrap().len(), 45);
    assert_eq!(
        full["card"]["features"],
        svc.card("demo").unwrap()["card"]["features"]
    );
    let (status, shown) = run(&home, &["card", "show", "demo"]);
    assert_eq!(status, 0, "{shown}");
    assert!(shown.contains("OmittedFeature0"));
    assert!(continuation(&shown).is_some());
}

#[test]
fn portfolio_save_receipt_distinguishes_preview_save_merge_and_replay() {
    let home = tempfile::tempdir().unwrap();
    let repos = tempfile::tempdir().unwrap();
    let (svc, _) = common::service(home.path());
    let repo = common::demo_repo(repos.path());
    svc.add_project(repo.to_str().unwrap(), Some("demo"), Some("Demo"))
        .unwrap();
    let payload = serde_json::json!({
        "greeting":"Guten Morgen",
        "park_or_revive": (0..24).map(|i| serde_json::json!({
            "project":"demo", "verdict": if i == 0 { "park" } else { "finish" },
            "why":format!("OmittedEvidence{i}{}", "x".repeat(550))
        })).collect::<Vec<_>>()
    })
    .to_string();
    let (status, preview) = run(
        home.path(),
        &["portfolio", "put", "--input-json", &payload, "--dry-run"],
    );
    assert_eq!(status, 0, "{preview}");
    assert!(preview.starts_with("Portfolio brief is valid. Dry run: nothing was saved."));
    assert!(
        preview.contains("assigned on save | verdict | demo: park | new"),
        "{preview}"
    );
    assert!(!preview.contains("OmittedEvidence"));
    assert_eq!(svc.portfolio().unwrap_err().code, "no_portfolio");

    let token = svc.portfolio_context(&[]).unwrap()["context_token"]
        .as_str()
        .unwrap()
        .to_owned();
    let args = [
        "portfolio",
        "put",
        "--input-json",
        &payload,
        "--context-token",
        &token,
    ];
    let (status, receipt) = run(home.path(), &args);
    assert_eq!(status, 0, "{receipt}");
    assert!(receipt.starts_with("Portfolio brief saved as version 1."));
    assert!(!receipt.lines().any(|line| line.starts_with("Undo:")));
    assert!(!receipt.contains("OmittedEvidence"));
    assert!(continuation(&receipt).is_none());
    let stored = svc.portfolio().unwrap();
    for item in stored["portfolio"]["park_or_revive"].as_array().unwrap() {
        assert!(receipt.contains(item["id"].as_str().unwrap()));
    }
    let (status, replay) = run(home.path(), &args);
    assert_eq!(status, 0, "{replay}");
    assert!(replay.starts_with("Portfolio brief already saved as version 1; no version was added."));

    let mut json_args = args.to_vec();
    json_args.push("--json");
    let (status, json) = run(home.path(), &json_args);
    assert_eq!(status, 0, "{json}");
    assert_eq!(
        serde_json::from_str::<Value>(&json).unwrap()["portfolio"],
        stored["portfolio"]
    );
    let (status, shown) = run(home.path(), &["portfolio", "show"]);
    assert_eq!(status, 0, "{shown}");
    assert!(shown.contains("OmittedEvidence"));
    assert!(continuation(&shown).is_some());

    let token = svc.portfolio_context(&[]).unwrap()["context_token"]
        .as_str()
        .unwrap()
        .to_owned();
    let (status, merged) = run(
        home.path(),
        &[
            "portfolio",
            "put",
            "--merge",
            "--input-json",
            r#"{"greeting":"Aktuell","colour":"blue"}"#,
            "--context-token",
            &token,
        ],
    );
    assert_eq!(status, 0, "{merged}");
    assert!(
        merged.contains(" kept (ID | kind | title | change)"),
        "{merged}"
    );
    assert!(merged.starts_with("Portfolio brief saved as version 2."));
    assert!(merged.contains("ignored unknown field: colour"));
    assert!(merged.lines().any(|line| line.starts_with("Undo: vwatch ")));
    assert!(!merged.contains("OmittedEvidence"));
    assert!(continuation(&merged).is_none());
    assert_eq!(
        svc.portfolio().unwrap()["portfolio"]["park_or_revive"],
        stored["portfolio"]["park_or_revive"]
    );
}

#[test]
fn facts_problems_are_failures_while_other_due_projects_remain_actionable() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("data");
    std::fs::create_dir(&home).unwrap();
    let (svc, _) = common::service(&home);
    let repo = common::demo_repo(temp.path());
    svc.add_project(repo.to_str().unwrap(), Some("demo"), Some("Demo"))
        .unwrap();
    let (status, measured) = run(&home, &["facts", "refresh", "demo", "--no-ci"]);
    assert_eq!(status, 0, "{measured}");
    assert!(
        !measured.contains("Error: -"),
        "successful measurement has no error diagnostic"
    );
    std::fs::write(repo.join("large-draft.txt"), vec![b'x'; 2_000_001]).unwrap();
    let (status, measured) = run(&home, &["facts", "refresh", "demo", "--no-ci"]);
    assert_eq!(status, 0, "repository Facts remain readable: {measured}");
    assert!(
        measured.contains("Incomplete measurements") && measured.contains("dirty_lines"),
        "{measured}"
    );
    let (status, shown) = run(&home, &["facts", "show", "demo"]);
    assert_eq!(status, 0, "{shown}");
    assert!(shown.contains("unknown, not zero"), "{shown}");
    svc.store()
        .add_project(
            "missing",
            "Missing folder",
            temp.path().join("absent").to_str().unwrap(),
            "2026-10-07T08:00:00Z",
        )
        .unwrap();
    svc.refresh_facts(Some(&["missing".to_owned()]), false)
        .unwrap();
    for args in [
        vec!["due", "--no-refresh"],
        vec!["runs", "start", "--no-refresh"],
    ] {
        let (status, text) = run(&home, &args);
        assert_eq!(status, 1, "{text}");
        assert!(text.starts_with("Error:"), "{text}");
        assert!(text.contains("missing"), "{text}");
        assert!(text.contains("demo"), "{text}");
        assert!(
            text.contains("results for the other projects remain available"),
            "{text}"
        );
        assert!(
            text.lines()
                .any(|line| line.starts_with("Next:") && line.ends_with("context demo")),
            "{text}"
        );
    }
}

#[test]
fn repeated_task_report_names_the_owner_confirmed_result() {
    let home = tempfile::tempdir().unwrap();
    let (svc, _) = common::service(home.path());
    let created = svc
        .create_task(serde_json::json!({"projects":[], "title":"Prüfen", "done_when":"Geprüft"}))
        .unwrap();
    let id = created["task"]["id"].as_i64().unwrap();
    for number in 0..40 {
        svc.report_task(
            id,
            "blocked",
            &format!("Attempt {number}: {}", "Detailed blocker ".repeat(10)),
            "",
        )
        .unwrap();
        svc.set_task_status(id, "assigned").unwrap();
    }
    svc.report_task(id, "done", "Fertig", "Prüfung bestanden")
        .unwrap();
    svc.set_task_status(id, "done").unwrap();
    let before = svc.tasks(None).unwrap();
    let (status, text) = run(
        home.path(),
        &[
            "tasks",
            "report",
            &id.to_string(),
            "--status",
            "done",
            "--result",
            "Fertig",
            "--evidence",
            "Prüfung bestanden",
        ],
    );
    assert_eq!(status, 0, "{text}");
    let first = text.lines().next().unwrap();
    assert!(
        first.contains("already reported")
            && first.contains("confirmed by the user")
            && first.contains("done"),
        "{text}"
    );
    assert!(!first.contains("blockage"), "{text}");
    assert!(
        continuation(&text).is_some(),
        "the saved history must span pages"
    );
    assert!(
        text.contains(&format!("ID: {id}"))
            && text.contains("Status: done")
            && text.contains("Revision:"),
        "identity and revision belong on the first page"
    );
    assert!(text.find("Revision:").unwrap() < text.find("History:").unwrap());
    assert_eq!(svc.tasks(None).unwrap(), before);
}

#[test]
fn open_questions_and_unchanged_projects_read_briefly() {
    let temp = tempfile::tempdir().unwrap();
    let repo = common::demo_repo(temp.path());
    let home = temp.path().join("data");
    std::fs::create_dir(&home).unwrap();
    let (svc, _) = common::service(&home);
    svc.add_project(repo.to_str().unwrap(), Some("demo"), Some("Demo"))
        .unwrap();
    let question = serde_json::json!([{"title": "Welches Format?", "options": [{"answer": "CSV"}, {"answer": "JSON", "effect": "Programme lesen es direkt."}], "recommended": 2}]);
    svc.put_card(
        "demo",
        common::card_with(serde_json::json!({"waiting_on_you": question})),
        false,
        false,
    )
    .unwrap();
    let (code, open) = run(&home, &["questions"]);
    assert_eq!(code, 0, "{open}");
    assert!(open.starts_with("1 open question for the owner"), "{open}");
    assert!(
        open.contains("| demo | shown ") && open.contains(" days | Welches Format?"),
        "{open}"
    );
    assert!(
        open.contains("2. JSON (recommended): Programme lesen es direkt."),
        "{open}"
    );
    assert!(!open.contains("Next:"), "only the owner can answer: {open}");

    svc.put_portfolio(serde_json::json!({"greeting": "Moin"}), false, false)
        .unwrap();
    let (code, context) = run(&home, &["portfolio", "context"]);
    assert_eq!(code, 0, "{context}");
    assert!(
        context.contains("Note: 1 projects unchanged since the previous brief are summaries"),
        "{context}"
    );
    let (code, detail) = run(&home, &["portfolio", "context", "--project", "demo"]);
    assert_eq!(code, 0, "{detail}");
    assert!(
        detail.starts_with("Full project details from the portfolio context."),
        "{detail}"
    );
    assert!(detail.contains("Programme lesen es direkt."), "{detail}");

    // A printed detail command must keep the selected instance even in a fresh
    // shell whose default is another database.
    let other = temp.path().join("other-instance");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_vWatch"))
        .env("VWATCH_HOME", &other)
        .args(["--data-dir", home.to_str().unwrap(), "portfolio", "context"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty());
    let text = String::from_utf8(output.stdout).unwrap();
    let details = text
        .split('`')
        .find(|part| part.starts_with("vwatch ") && part.contains("portfolio context --project"))
        .expect("printed full-card command");
    assert!(details.contains("--instance p_"), "{details}");
    let replay = std::process::Command::new(env!("CARGO_BIN_EXE_vWatch"))
        .env("VWATCH_HOME", &other)
        .args(details.split_whitespace().skip(1))
        .output()
        .unwrap();
    assert!(replay.status.success(), "{replay:?}");
    assert!(replay.stderr.is_empty());
    assert!(String::from_utf8_lossy(&replay.stdout).contains("Programme lesen es direkt."));
    assert!(
        !other.exists(),
        "the detail read must not open another instance"
    );
}
