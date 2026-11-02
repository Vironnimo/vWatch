mod common;

use chrono::Duration;
use common::{card_with, demo_repo, service};
use serde_json::{json, Value};

fn changes(svc: &vwatch::VWatch) -> Value {
    svc.state(false).unwrap()["changes"].clone()
}

fn acknowledge(svc: &vwatch::VWatch) {
    let current = changes(svc);
    svc.mark_changes_read(current["token"].as_str().unwrap())
        .unwrap();
}

#[test]
fn github_changes_drive_review_and_explicit_reading_without_local_git_changes() {
    use std::sync::{Arc, Mutex};
    let tmp = tempfile::tempdir().unwrap();
    let remote = Arc::new(Mutex::new(
        json!({"state":"ok","repo":"o/r","url":"https://github.com/o/r",
        "issues":{"state":"ok","total_open":0,"open_complete":true,"closed_complete":true,"items":[]},
        "pull_requests":{"state":"ok","total_open":0,"open_complete":true,"closed_complete":true,"items":[]}}),
    ));
    let observed = remote.clone();
    let store = vwatch::store::Store::open(&tmp.path().join("vwatch.db")).unwrap();
    let now = chrono::DateTime::parse_from_rfc3339("2026-09-30T08:00:00Z")
        .unwrap()
        .to_utc();
    let time = Arc::new(Mutex::new(now));
    let tick = time.clone();
    let svc = vwatch::VWatch::with_parts(
        store,
        Box::new(move || *tick.lock().unwrap()),
        Box::new(move |_, _, _, _| {
            let mut facts = common::measured_facts(1);
            facts["github"] = observed.lock().unwrap().clone();
            facts
        }),
    );
    let repo = tmp.path().join("demo");
    std::fs::create_dir(&repo).unwrap();
    svc.add_project(repo.to_str().unwrap(), None, None).unwrap();
    svc.put_card("demo", common::card(), false, false).unwrap();
    acknowledge(&svc);
    let viewed = changes(&svc);
    let mut item = json!({"number":12,"title":"Export broken","state":"open","url":"https://github.com/o/r/issues/12",
        "updated_at":"2026-09-30T08:01:00Z","is_bug":true});
    remote.lock().unwrap()["issues"]["items"] = json!([item]);
    remote.lock().unwrap()["issues"]["total_open"] = json!(1);
    let due = svc.due(14, true).unwrap();
    assert_eq!(due["projects"][0]["reason"], "github_changed");
    assert_eq!(
        svc.state(false).unwrap()["projects"][0]["card_outdated"],
        true
    );
    assert_eq!(
        svc.context("demo").unwrap()["facts"]["github"]["issues"]["total_open"],
        1
    );
    assert_eq!(
        svc.portfolio_context(&[]).unwrap()["projects"][0]["facts"]["github"]["issues"]
            ["total_open"],
        1
    );
    assert_eq!(
        svc.mark_changes_read(viewed["token"].as_str().unwrap())
            .unwrap_err()
            .code,
        "stale_changes"
    );
    let state = svc.state(true).unwrap();
    assert_eq!(state["projects"][0]["github_unread"], true);
    assert_eq!(state["projects"][0]["card_unread"], false);
    assert_eq!(
        state["changes"]["entries"][0]["target"],
        json!({"section":"github","url":item["url"],"number":12,"kind":"issues"})
    );
    acknowledge(&svc);
    svc.put_card("demo", common::card(), false, false).unwrap();
    assert!(svc.due(14, false).unwrap()["projects"]
        .as_array()
        .unwrap()
        .is_empty());
    let context = svc.context("demo").unwrap()["context_token"].clone();
    let sample_count = svc.facts_history("demo").unwrap()["samples"]
        .as_array()
        .unwrap()
        .len();
    *time.lock().unwrap() += Duration::minutes(1);
    svc.refresh_facts(None, true).unwrap();
    assert_eq!(
        svc.context("demo").unwrap()["context_token"],
        context,
        "An identical later refresh preserves an Agent's pending context"
    );
    assert_eq!(
        svc.facts_history("demo").unwrap()["samples"]
            .as_array()
            .unwrap()
            .len(),
        sample_count,
        "An identical same-day refresh does not duplicate GitHub history"
    );
    let saved = remote.lock().unwrap().clone();
    *remote.lock().unwrap() = json!({"state":"unknown","repo":"o/r","issues":{"state":"unknown"},"pull_requests":{"state":"unknown"}});
    svc.refresh_facts(None, true).unwrap();
    assert_eq!(changes(&svc)["total"], 0);
    assert!(svc.due(14, false).unwrap()["projects"]
        .as_array()
        .unwrap()
        .is_empty());
    assert_eq!(
        svc.store().facts("demo").unwrap().unwrap().data["github"]["issues"]["last_success"]
            ["total_open"],
        1
    );
    // A second failed refresh cannot drop the last known evidence.
    svc.refresh_facts(None, true).unwrap();
    assert_eq!(changes(&svc)["total"], 0);
    *remote.lock().unwrap() = saved;
    item["state"] = json!("closed");
    remote.lock().unwrap()["issues"]["items"] = json!([item]);
    remote.lock().unwrap()["issues"]["total_open"] = json!(0);
    svc.refresh_facts(None, true).unwrap();
    assert_eq!(changes(&svc)["entries"][0]["kind"], "resolved");
    assert_eq!(
        changes(&svc)["entries"][0]["title_prefix"],
        "GitHub item closed"
    );
    acknowledge(&svc);
    let stable = changes(&svc);
    svc.refresh_facts(None, true).unwrap();
    assert_eq!(
        changes(&svc),
        stable,
        "Retrieval metadata never changes the read token"
    );
    // A comment on a previously closed issue is an update, not another closure.
    item["comments"] = json!(1);
    remote.lock().unwrap()["issues"]["items"] = json!([item]);
    svc.refresh_facts(None, true).unwrap();
    assert_eq!(
        changes(&svc)["entries"][0]["title_prefix"],
        "GitHub item updated"
    );
    assert_eq!(changes(&svc)["entries"][0]["kind"], "new");
    acknowledge(&svc);
    svc.put_card("demo", common::card(), false, false).unwrap();
    // A new observed item in a capped list still needs review and remains unread.
    item["number"] = json!(13);
    item["state"] = json!("open");
    remote.lock().unwrap()["issues"]["items"] = json!([item]);
    remote.lock().unwrap()["issues"]["total_open"] = json!(1001);
    remote.lock().unwrap()["issues"]["open_complete"] = json!(false);
    svc.refresh_facts(None, true).unwrap();
    assert_eq!(changes(&svc)["total"], 1);
    assert_eq!(
        svc.due(14, false).unwrap()["projects"][0]["reason"],
        "github_changed"
    );
    // Missing entries in a capped snapshot are not evidence of closure, and cannot erase unread evidence.
    remote.lock().unwrap()["issues"]["items"] = json!([]);
    remote.lock().unwrap()["issues"]["open_complete"] = json!(false);
    svc.refresh_facts(None, true).unwrap();
    assert_eq!(changes(&svc)["total"], 1);
    assert_eq!(
        changes(&svc)["entries"][0]["title_prefix"],
        "New GitHub item"
    );
    assert_eq!(
        svc.due(14, false).unwrap()["projects"][0]["reason"],
        "github_changed"
    );
    acknowledge(&svc);
    svc.put_card("demo", common::card(), false, false).unwrap();
    svc.refresh_facts(None, true).unwrap();
    assert_eq!(changes(&svc)["total"], 0);
    assert!(svc.due(14, false).unwrap()["projects"]
        .as_array()
        .unwrap()
        .is_empty());
}

fn titles(digest: &Value, kind: &str) -> Vec<String> {
    digest["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["kind"] == kind)
        .map(|entry| entry["title"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn meaningful_changes_persist_until_the_viewed_snapshot_is_acknowledged() {
    let tmp = tempfile::tempdir().unwrap();
    let (svc, clock) = service(tmp.path());
    svc.add_project(demo_repo(tmp.path()).to_str().unwrap(), None, None)
        .unwrap();
    svc.put_card(
        "demo",
        card_with(json!({
            "open_ends": [{"title": "Alten Export prüfen", "source": "src/export.rs"}],
            "waiting_on_you": [{"title": "Welche Darstellung?", "source": "ui/app.js"}],
        })),
        false,
        false,
    )
    .unwrap();
    assert_eq!(
        changes(&svc)["has_baseline"],
        false,
        "Background reads cannot mark anything read"
    );
    assert_eq!(svc.state(true).unwrap()["changes"]["total"], 0);
    assert_eq!(
        changes(&svc)["has_baseline"],
        false,
        "Even the first visit is not a read acknowledgement"
    );
    acknowledge(&svc);
    let before = changes(&svc)["since"].clone();

    clock.advance(Duration::hours(2));
    svc.put_card("demo", card_with(json!({
        "open_ends": [{"title": "Neue Suche prüfen", "detail": "Ergebnisse fehlen noch.", "source": "src/search.rs"}],
        // A fresh generated question id must not make an unchanged question new.
        "waiting_on_you": [{"title": "Welche Darstellung?", "source": "ui/app.js"}],
        "recent_changes": [{"date": "2026-09-30", "title": "Suche ergänzt", "detail": "Ergebnisse jetzt im Fenster."}],
    })), false, false).unwrap();
    let digest = svc.state(true).unwrap()["changes"].clone();
    assert_eq!(
        digest["since"], before,
        "Opening the window again does not acknowledge unread work"
    );
    assert_eq!(digest["total"], 3);
    let targets: Vec<Value> = digest["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["target"].clone())
        .collect();
    assert!(targets.contains(&json!({"section":"recent","date":"2026-09-30","title":"Suche ergänzt","detail":"Ergebnisse jetzt im Fenster."})));
    assert!(targets
        .contains(&json!({"section":"open","title":"Neue Suche prüfen","source":"src/search.rs"})));
    assert!(targets.contains(
        &json!({"section":"open","title":"Alten Export prüfen","source":"src/export.rs"})
    ));
    assert!(titles(&digest, "new").contains(&"New open end: Neue Suche prüfen".to_owned()));
    assert!(titles(&digest, "new").contains(&"New: Suche ergänzt".to_owned()));
    assert!(titles(&digest, "resolved")
        .contains(&"No longer open in the Card: Alten Export prüfen".to_owned()));
    assert_eq!(changes(&svc)["entries"], digest["entries"]);

    drop(svc);
    let (svc, _) = service(tmp.path());
    assert_eq!(
        changes(&svc)["entries"],
        digest["entries"],
        "The baseline survives app restarts"
    );
    svc.put_card(
        "demo",
        json!({"decisions": ["Suche bleibt lokal."]}),
        true,
        false,
    )
    .unwrap();
    let error = svc
        .mark_changes_read(digest["token"].as_str().unwrap())
        .unwrap_err();
    assert_eq!(error.code, "stale_changes");
    assert_eq!(
        changes(&svc)["total"],
        4,
        "A stale acknowledgement loses no changes"
    );
    let current = changes(&svc);
    assert!(current["entries"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["target"] == json!({"section":"decision","title":"Suche bleibt lokal."})));
    assert_eq!(
        svc.mark_changes_read(current["token"].as_str().unwrap())
            .unwrap()["changes"]["total"],
        0
    );
    assert_eq!(changes(&svc)["total"], 0);

    // Stable content does not become unread when ids, incidental age or spacing change.
    svc.put_card("demo", json!({
        "waiting_on_you": [{"title": "Welche Darstellung?", "source": "ui/app.js"}],
        "open_ends": [{"title": "Neue  Suche prüfen", "detail": "Ergebnisse fehlen noch.", "source": "src/search.rs", "age_days": 7}],
    }), true, false).unwrap();
    assert_eq!(changes(&svc)["total"], 0);
}

#[test]
fn an_owner_reply_is_only_incorporated_after_a_subsequent_card_consumes_it() {
    let tmp = tempfile::tempdir().unwrap();
    let (svc, _) = service(tmp.path());
    svc.add_project(demo_repo(tmp.path()).to_str().unwrap(), None, None)
        .unwrap();
    svc.put_card(
        "demo",
        card_with(json!({
            "waiting_on_you": [{"title": "Welche Farbe?", "source": "ui/theme.css"}],
        })),
        false,
        false,
    )
    .unwrap();
    let id = svc.card("demo").unwrap()["card"]["waiting_on_you"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    acknowledge(&svc);
    svc.set_feedback(&id, Some("answered"), Some("Blau"))
        .unwrap();
    assert_eq!(
        svc.state(false).unwrap()["projects"][0]["pending_owner_replies"],
        1
    );
    assert!(titles(&changes(&svc), "decision_applied").is_empty());
    let after_answer = changes(&svc);
    svc.mark_changes_read(after_answer["token"].as_str().unwrap())
        .unwrap();
    svc.put_card("demo", json!({"waiting_on_you": []}), true, false)
        .unwrap();
    assert_eq!(
        svc.state(false).unwrap()["projects"][0]["pending_owner_replies"],
        0
    );
    let applied = changes(&svc);
    assert_eq!(
        titles(&applied, "decision_applied"),
        vec!["Answer incorporated into Card: Welche Farbe?"]
    );
    assert_eq!(applied["entries"][0]["detail"], "Blau");
    assert_eq!(
        applied["entries"][0]["target"],
        json!({"section":"question","id":id})
    );
    assert!(!applied.to_string().contains("implementiert"));
    svc.mark_changes_read(applied["token"].as_str().unwrap())
        .unwrap();
    svc.put_card(
        "demo",
        json!({"headline": "Alles weiterhin ruhig"}),
        true,
        false,
    )
    .unwrap();
    assert_eq!(
        changes(&svc)["total"],
        0,
        "The same consumed reply appears only once"
    );

    svc.set_feedback(&id, Some("answered"), Some("Grün"))
        .unwrap();
    assert!(
        titles(&changes(&svc), "decision_applied").is_empty(),
        "An edited answer has not been read by the old card"
    );
    svc.put_card("demo", json!({"headline": "Antwort geprüft"}), true, false)
        .unwrap();
    assert_eq!(titles(&changes(&svc), "decision_applied").len(), 1);
    assert_eq!(changes(&svc)["entries"][0]["detail"], "Grün");
}

#[test]
fn measured_fact_changes_stay_in_project_facts_without_invalidating_the_digest() {
    let tmp = tempfile::tempdir().unwrap();
    let (svc, _) = service(tmp.path());
    svc.add_project(demo_repo(tmp.path()).to_str().unwrap(), None, None)
        .unwrap();
    let base = json!({
        "ok": true, "is_git": true, "has_remote": true, "head": "first",
        "dirty": {"files": 0,"lines_added":0,"lines_removed":0,"line_counts":{"ok":true,"partial":false,"errors":[]}}, "ahead": 0, "ci": {"state": "green"},
        "branches": {"unmerged": []}, "worktrees": {"items": []},
    });
    svc.store()
        .save_facts("demo", "2026-09-30T08:00:00Z", "base", &base)
        .unwrap();
    acknowledge(&svc);
    svc.put_card(
        "demo",
        card_with(json!({"open_ends": [{"title": "Export verschluckt Zeilen"}]})),
        false,
        false,
    )
    .unwrap();
    let viewed = changes(&svc);
    assert_eq!(viewed["total"], 1);
    let busy = json!({
        "ok": true, "is_git": true, "has_remote": false, "head": "second",
        "dirty": {"files": 3,"lines_added":0,"lines_removed":0,"line_counts":{"ok":true,"partial":false,"errors":[]}}, "ahead": 6, "ci": {"state": "red"},
        "branches": {"unmerged": [{"name": "feature"}]},
        "worktrees": {"items": [{"path": "C:/work/feature", "head": "topic", "dirty_files": 2, "prunable": true}]},
    });
    for (label, facts) in [
        ("busy", busy.clone()),
        ("no_ci", {
            let mut f = busy.clone();
            f["ci"]["state"] = json!("none");
            f
        }),
        ("unknown", {
            let mut f = busy.clone();
            f["ci"]["state"] = json!("unknown");
            f
        }),
        ("failed", json!({"ok": false, "error": "path_missing"})),
        ("incomplete_lines", {
            let mut f = busy.clone();
            f["dirty"]["lines_added"] = Value::Null;
            f["dirty"]["lines_removed"] = Value::Null;
            f["dirty"]["line_counts"] =
                json!({"ok":false,"partial":true,"errors":["untracked_size_limit"]});
            f
        }),
        ("clean", base),
        ("busy_again", busy),
    ] {
        svc.store()
            .save_facts("demo", "2026-09-30T09:00:00Z", label, &facts)
            .unwrap();
        let state = svc.state(false).unwrap();
        assert_eq!(
            state["projects"][0]["facts"], facts,
            "{label}: measured facts stay visible"
        );
        assert_eq!(
            state["changes"], viewed,
            "{label}: only meaningful card changes belong in the digest"
        );
    }
    svc.set_warning_ack("demo", "no_remote", Some("Bleibt absichtlich lokal."))
        .unwrap();
    assert_eq!(
        changes(&svc),
        viewed,
        "Acknowledging a warning does not affect the digest"
    );
    assert_eq!(
        svc.mark_changes_read(viewed["token"].as_str().unwrap())
            .unwrap()["changes"]["total"],
        0,
        "Facts refreshed after reading must not prevent acknowledging the viewed changes"
    );

    svc.put_card(
        "demo",
        json!({"open_ends": [{"title": "Weiterer Befund"}]}),
        true,
        false,
    )
    .unwrap();
    svc.set_status("demo", Some("archived"), None).unwrap();
    assert_eq!(
        changes(&svc)["total"],
        0,
        "Archiving hides a project without declaring its work completed"
    );
}

#[test]
fn legacy_fact_snapshots_keep_the_read_baseline_and_only_compare_card_changes() {
    let tmp = tempfile::tempdir().unwrap();
    let (svc, _) = service(tmp.path());
    svc.add_project(demo_repo(tmp.path()).to_str().unwrap(), None, None)
        .unwrap();
    svc.put_card(
        "demo",
        card_with(json!({"open_ends": [{"title": "Alten Export prüfen"}]})),
        false,
        false,
    )
    .unwrap();
    acknowledge(&svc);
    let mut legacy = svc.store().pref("changes_read").unwrap().unwrap();
    legacy["at"] = json!("2026-09-29T08:00:00Z");
    legacy["snapshot"]["projects"][0]["facts"] = json!({
        "ok": true, "has_remote": false, "dirty": {"files": 3}, "ahead": 6,
        "ci": {"state": "red"}, "branches": {"unmerged": [{"name": "feature"}]},
        "worktrees": {"items": [{"path": "C:/work/feature"}]},
    });
    svc.store().set_pref("changes_read", &legacy).unwrap();
    svc.put_card(
        "demo",
        json!({"recent_changes": [{
            "date": "2026-09-30", "title": "Suche ergänzt", "detail": "Ergebnisse jetzt im Fenster."
        }]}),
        true,
        false,
    )
    .unwrap();

    let digest = svc.state(true).unwrap()["changes"].clone();
    assert_eq!(digest["since"], legacy["at"]);
    assert_eq!(digest["total"], 1);
    assert_eq!(titles(&digest, "new"), vec!["New: Suche ergänzt"]);
    assert!(titles(&digest, "resolved").is_empty());
    assert_eq!(svc.store().pref("changes_read").unwrap().unwrap(), legacy);
    svc.mark_changes_read(digest["token"].as_str().unwrap())
        .unwrap();
    assert_eq!(changes(&svc)["total"], 0);
    assert!(
        svc.store().pref("changes_read").unwrap().unwrap()["snapshot"]["projects"][0]
            .get("facts")
            .is_none()
    );
}

#[test]
fn concurrent_writes_cannot_be_silently_included_in_read_acknowledgement() {
    let tmp = tempfile::tempdir().unwrap();
    let (owner, _) = service(tmp.path());
    owner
        .add_project(demo_repo(tmp.path()).to_str().unwrap(), None, None)
        .unwrap();
    acknowledge(&owner);
    let viewed = changes(&owner);
    let (agent, _) = service(tmp.path());
    agent
        .put_card(
            "demo",
            card_with(json!({
                "open_ends": [{"title": "Concurrent new work"}],
            })),
            false,
            false,
        )
        .unwrap();
    assert_eq!(
        owner
            .mark_changes_read(viewed["token"].as_str().unwrap())
            .unwrap_err()
            .code,
        "stale_changes"
    );
    assert_eq!(
        titles(&changes(&owner), "new"),
        vec!["New open end: Concurrent new work"]
    );
}

#[test]
fn report_and_event_markers_share_the_explicit_read_snapshot() {
    let tmp = tempfile::tempdir().unwrap();
    let (svc, clock) = service(tmp.path());
    svc.add_project(demo_repo(tmp.path()).to_str().unwrap(), None, None)
        .unwrap();
    let original =
        json!({"date": "2026-09-30", "title": "Suche ergänzt", "detail": "Ergebnisse im Fenster."});
    svc.put_card(
        "demo",
        card_with(json!({
            "recent_changes": [original],
            "open_ends": [{"title": "Export prüfen", "source": "src/export.rs", "age_days": 1}],
        })),
        false,
        false,
    )
    .unwrap();
    let unvisited = svc.state(false).unwrap();
    assert!(unvisited["projects"][0]["card_unread"].is_null());
    assert!(unvisited["projects"][0]["unread_recent_changes"].is_null());
    svc.state(true).unwrap();
    assert!(svc.store().pref("changes_read").unwrap().is_none());
    acknowledge(&svc);
    let baseline = svc.store().pref("changes_read").unwrap();
    assert_eq!(
        svc.state(false).unwrap()["projects"][0]["card_unread"],
        false
    );

    // A fresh save, new item ids and incidental age/spacing changes do not invent news.
    clock.advance(Duration::hours(2));
    svc.put_card("demo", json!({"open_ends": [{"title": "Export  prüfen", "source": "src/export.rs", "age_days": 3}]}), true, false).unwrap();
    assert_eq!(
        svc.state(true).unwrap()["projects"][0]["card_unread"],
        false
    );
    assert_eq!(svc.store().pref("changes_read").unwrap(), baseline);

    let shown = changes(&svc);
    svc.put_card(
        "demo",
        json!({"headline": "Die Suche ist jetzt nutzbar"}),
        true,
        false,
    )
    .unwrap();
    let state = svc.state(true).unwrap();
    assert_eq!(state["projects"][0]["card_unread"], true);
    assert_eq!(state["projects"][0]["unread_recent_changes"], json!([]));
    assert_eq!(
        state["changes"]["total"], 0,
        "Other report changes do not fill the curated digest"
    );
    assert_eq!(
        svc.mark_changes_read(shown["token"].as_str().unwrap())
            .unwrap_err()
            .code,
        "stale_changes"
    );

    svc.put_card("demo", json!({"recent_changes": [original, {
        "date": "2026-09-29", "title": "Nachgetragener älterer Befund", "detail": "War vorher nicht im Bericht."
    }]}), true, false).unwrap();
    clock.advance(Duration::days(1));
    let state = svc.state(true).unwrap();
    assert_eq!(
        state["projects"][0]["unread_recent_changes"],
        json!([1]),
        "Unread follows content, not the visit or event date"
    );
    acknowledge(&svc);
    assert_eq!(
        svc.state(false).unwrap()["projects"][0]["card_unread"],
        false
    );
    assert_eq!(
        svc.state(false).unwrap()["projects"][0]["unread_recent_changes"],
        json!([])
    );

    // Repeated titles and descriptions can refer to separate dated events.
    svc.put_card("demo", json!({"recent_changes": [original, {
        "date": "2026-10-01", "title": "Suche ergänzt", "detail": "Ergebnisse im Fenster."
    }, {
        "date": "2026-10-01", "title": "Suche ergänzt", "detail": "Auch die Filter funktionieren."
    }]}), true, false).unwrap();
    let state = svc.state(false).unwrap();
    assert_eq!(state["projects"][0]["unread_recent_changes"], json!([1, 2]));
    assert_eq!(titles(&state["changes"], "new").len(), 2);
}
