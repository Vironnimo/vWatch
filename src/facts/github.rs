//! Bounded, read-only GitHub collaboration snapshots. Git remains untouched.
use super::{github_slug, run, GH_TIMEOUT};
use serde_json::{json, Value};
use std::{collections::BTreeMap, path::Path, time::Instant};

const OPEN_LIMIT: usize = 1000;
const CLOSED_LIMIT: usize = 100;

pub(super) fn skipped(remotes: &[(String, String)]) -> Value {
    let mut ordered: Vec<_> = remotes.iter().collect();
    ordered.sort_by_key(|(name, _)| name != "origin");
    match ordered.iter().find_map(|(_, url)| github_slug(url)) {
        Some(slug) => {
            json!({"state":"skipped", "url":format!("https://github.com/{slug}"), "repo":slug})
        }
        None => json!({"state":"none"}),
    }
}

pub(super) fn collect(repo: &Path, remotes: &[(String, String)]) -> Value {
    let mut ordered: Vec<_> = remotes.iter().collect();
    ordered.sort_by_key(|(name, _)| name != "origin");
    let Some(slug) = ordered.iter().find_map(|(_, url)| github_slug(url)) else {
        return json!({"state": "none"});
    };
    let (owner, name) = slug.split_once('/').expect("validated GitHub slug");
    let (prs, issues) = std::thread::scope(|scope| {
        let prs = scope.spawn(|| lookup(repo, owner, name, true));
        let issues = lookup(repo, owner, name, false);
        (prs.join().expect("GitHub lookup"), issues)
    });
    json!({"state": if prs["state"] == "ok" && issues["state"] == "ok" {"ok"} else {"unknown"},
        "repo": slug, "url": format!("https://github.com/{slug}"),
        "pull_requests": prs, "issues": issues})
}

fn lookup(repo: &Path, owner: &str, name: &str, pr: bool) -> Value {
    let start = Instant::now();
    read_pages(owner, name, pr, |query, cursor| {
        let remaining = GH_TIMEOUT.checked_sub(start.elapsed())?;
        let cursor = format!("cursor={cursor}");
        let query = format!("query={query}");
        let owner = format!("owner={owner}");
        let name = format!("name={name}");
        let mut args = vec!["api", "graphql", "-f", &query, "-f", &owner, "-f", &name];
        if !cursor.ends_with('=') {
            args.extend(["-f", &cursor]);
        }
        let (ok, output) = run("gh", &args, repo, remaining);
        // Raw subprocess errors can contain credentials or private response data.
        ok.then(|| serde_json::from_str(&output).ok()).flatten()
    })
}

fn read_pages(
    _owner: &str,
    _name: &str,
    pr: bool,
    mut request: impl FnMut(&str, &str) -> Option<Value>,
) -> Value {
    let connection = if pr { "pullRequests" } else { "issues" };
    let closed = if pr { "[CLOSED,MERGED]" } else { "[CLOSED]" };
    let extra = if pr {
        "isDraft reviewDecision headRefName baseRefName statusCheckRollup { state }"
    } else {
        "issueType { name }"
    };
    let fields = format!("number title url state createdAt updatedAt closedAt author {{ login }} labels(first:100) {{ nodes {{ name }} pageInfo {{ hasNextPage }} }} comments {{ totalCount }} {extra}");
    let query = format!(
        r#"query($owner:String!,$name:String!,$cursor:String) {{ repository(owner:$owner,name:$name) {{
        open:{connection}(first:100,after:$cursor,states:OPEN,orderBy:{{field:UPDATED_AT,direction:DESC}}) {{ totalCount pageInfo {{ hasNextPage endCursor }} nodes {{ {fields} }} }}
        recent:{connection}(first:{CLOSED_LIMIT},states:{closed},orderBy:{{field:UPDATED_AT,direction:DESC}}) {{ totalCount nodes {{ {fields} }} }}
    }} }}"#
    );
    let mut cursor = String::new();
    let mut items = BTreeMap::new();
    let mut total_open = None;
    let mut total_closed = 0;
    let mut closed_items = Vec::new();
    loop {
        let Some(response) = request(&query, &cursor) else {
            return json!({"state":"unknown", "reason":"github_unavailable"});
        };
        if response.get("errors").is_some() && response["errors"] != json!([]) {
            return json!({"state":"unknown", "reason":"github_unavailable"});
        }
        let repository = &response["data"]["repository"];
        let open = &repository["open"];
        let Some(count) = open["totalCount"].as_u64() else {
            return json!({"state":"unknown", "reason":"invalid_response"});
        };
        let Some(nodes) = open["nodes"].as_array() else {
            return json!({"state":"unknown", "reason":"invalid_response"});
        };
        if total_open.is_none() {
            total_open = Some(count);
            let Some(recent) = repository["recent"]["nodes"].as_array() else {
                return json!({"state":"unknown", "reason":"invalid_response"});
            };
            total_closed = repository["recent"]["totalCount"].as_u64().unwrap_or(0);
            closed_items = recent.clone();
        } else if total_open != Some(count) {
            // Pagination is not an atomic GitHub snapshot.
            return json!({"state":"unknown", "reason":"github_changed_during_measurement"});
        }
        for node in nodes {
            let Some(item) = normalize(node, pr) else {
                return json!({"state":"unknown", "reason":"invalid_response"});
            };
            items.insert(item["number"].as_u64().unwrap(), item);
        }
        let has_more = open["pageInfo"]["hasNextPage"] == true;
        if !has_more || items.len() >= OPEN_LIMIT {
            let complete = !has_more && items.len() as u64 == count;
            for node in &closed_items {
                let Some(item) = normalize(node, pr) else {
                    return json!({"state":"unknown", "reason":"invalid_response"});
                };
                // A state transition during pagination invalidates the snapshot.
                if items
                    .insert(item["number"].as_u64().unwrap(), item)
                    .is_some()
                {
                    return json!({"state":"unknown", "reason":"github_changed_during_measurement"});
                }
            }
            return json!({"state":"ok", "total_open":count, "open_complete":complete,
                "closed_complete":total_closed <= CLOSED_LIMIT as u64,
                "items":items.into_values().collect::<Vec<_>>()});
        }
        let Some(next) = open["pageInfo"]["endCursor"]
            .as_str()
            .filter(|s| !s.is_empty() && *s != cursor)
        else {
            return json!({"state":"unknown", "reason":"invalid_response"});
        };
        cursor = next.to_owned();
    }
}

fn normalize(node: &Value, pr: bool) -> Option<Value> {
    let number = node["number"].as_u64()?;
    let state = node["state"].as_str()?;
    if !matches!(state, "OPEN" | "CLOSED" | "MERGED") {
        return None;
    }
    let url = node["url"].as_str()?;
    if !url.starts_with("https://github.com/") {
        return None;
    }
    let mut labels: Vec<_> = node["labels"]["nodes"]
        .as_array()?
        .iter()
        .filter_map(|l| l["name"].as_str())
        .collect();
    labels.sort_unstable();
    let issue_type = node["issueType"]["name"].as_str();
    let bug = !pr
        && (issue_type.is_some_and(|t| t.eq_ignore_ascii_case("bug"))
            || labels.iter().any(|l| l.eq_ignore_ascii_case("bug")));
    let mut item = json!({"number":number,"title":node["title"].as_str()?,"url":url,
        "state":state.to_ascii_lowercase(), "author":node["author"]["login"],
        "created_at":node["createdAt"].as_str()?,"updated_at":node["updatedAt"].as_str()?,
        "closed_at":node["closedAt"],"labels":labels,"labels_complete":node["labels"]["pageInfo"]["hasNextPage"] == false,
        "comments":node["comments"]["totalCount"].as_u64()?,"is_bug":bug,"issue_type":issue_type});
    if pr {
        item["draft"] = node["isDraft"].clone();
        item["review"] = node["reviewDecision"].clone();
        item["checks"] = node["statusCheckRollup"]["state"].clone();
        item["head_branch"] = node["headRefName"].clone();
        item["base_branch"] = node["baseRefName"].clone();
    }
    Some(item)
}

/// Semantic evidence, excluding retrieval times, errors and ordering.
pub(crate) fn basis(snapshot: &Value) -> Value {
    let mut value = json!({"repo":snapshot["repo"]});
    for kind in ["pull_requests", "issues"] {
        let current = &snapshot[kind];
        let section = if current["state"] == "ok" {
            current
        } else {
            &current["last_success"]
        };
        if section["state"] == "ok" {
            let mut items = BTreeMap::new();
            for key in ["retained_items", "items"] {
                for item in section[key].as_array().into_iter().flatten() {
                    if let Some(number) = item["number"].as_u64() {
                        items.insert(number, item.clone());
                    }
                }
            }
            value[kind] = json!(items.into_values().collect::<Vec<_>>());
        }
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshots_page_open_items_and_keep_closed_evidence_without_guessing_failures() {
        let item = |n, state| {
            json!({"number":n,"title":"Bug <script>","url":format!("https://github.com/o/r/issues/{n}"),"state":state,
            "createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-11-01T00:00:00Z","comments":{"totalCount":0},
            "labels":{"nodes":[{"name":"bug"}],"pageInfo":{"hasNextPage":false}}})
        };
        let mut calls = 0;
        let snapshot = read_pages("o", "r", false, |_, cursor| {
            calls += 1;
            Some(json!({"data":{"repository":{
                "open":{"totalCount":2,"nodes":[item(calls,"OPEN")],"pageInfo":{"hasNextPage":cursor.is_empty(),"endCursor":"next"}},
                "recent":{"totalCount":101,"nodes":[item(3,"CLOSED")]}
            }}}))
        });
        assert_eq!(calls, 2);
        assert_eq!(snapshot["total_open"], 2);
        assert_eq!(snapshot["open_complete"], true);
        assert_eq!(snapshot["closed_complete"], false);
        assert_eq!(snapshot["items"][0]["is_bug"], true);
        assert_eq!(snapshot["items"][2]["state"], "closed");
        for response in [
            None,
            Some(json!({"data":null,"errors":[{"message":"secret"}]})),
            Some(json!({"data":{"repository":null}})),
        ] {
            let failed = read_pages("o", "r", true, |_, _| response.clone());
            assert_eq!(failed["state"], "unknown");
            assert!(failed["total_open"].is_null());
            assert!(!failed.to_string().contains("secret"));
        }
    }
}
