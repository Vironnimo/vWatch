# Repository facts

This domain measures repository state and supplies the factual basis for vWatch's reports without interpreting or changing the watched repositories.

## Overview

- `src/facts.rs` owns collection/reuse coordination, shared commit history, CI lookup, rebuildable-space measurement, and the basis/fingerprint used by due detection.
- Private `src/facts/process.rs` owns bounded command execution and read-only Git configuration; `src/facts/working_tree.rs` owns status/dirty measurements, side checkouts/branches, overnight work and collisions. Their interfaces remain inside the facts owner.
- `src/facts/statistics.rs` owns working-tree code/language counts and reconstructed daily activity/hotspots. It does not store observations or compare saved documents.
- `src/service.rs` selects and refreshes watched projects, supplies previous measurements, carries daily space measurements forward and persists results. `src/store/history.rs` retains observations; `src/service/statistics.rs` assembles history and coverage-aware comparisons. See `application.md` and `persistence.md` before changing those responsibilities.
- The desktop renders measurements directly; agents supply interpretation separately. A configured remote is not proof of a backup, and unavailable measurements must remain distinguishable from measured zero.

## Interfaces

`collect(path, today, with_ci)` is the full measurement entry point. `collect_reusing` additionally accepts the last facts from the same folder. It can reuse expensive measurements only when their inputs still hold; callers must not pass a different folder's prior state. Missing paths, unreadable Git history/status and a HEAD/branch change during collection produce unsuccessful facts rather than a current-looking successful snapshot.

The result has overall readability plus submeasurement state. Check both levels: successful repository collection does not guarantee a complete source scan or CI result. Collection is not an atomic repository snapshot; the final HEAD/branch guard catches those changes, not every concurrent filesystem edit.

`basis` selects changes that can invalidate a project report, and `fingerprint` hashes that basis. Head commits, uncommitted work, unpushed counts, documentation timestamps, side-work heads and readability participate. New informational fields stay outside the basis so adding a chart or measurement does not make all cards due. The service owns separate CI/due-reason rules; changing a reason is an agent-interface contract change.

`space` is separate from normal collection because directory walking is expensive. The service reuses it within the measurement day. It reports rebuildable directories for the owner to assess; it never removes them. Historical recording and retention are persistence responsibilities, not part of collection.

## Conventions

Use the existing `git`/`run` helpers. They disable prompts and pagers, avoid optional locks and index auto-refresh, capture both streams and impose deadlines. Diff reads disable external diff/text conversion where used. Do not introduce writes such as fetch, checkout, commit, push or cleanup into collection, including as a shortcut for stale remote state.

The collector represents unknown upstream comparisons with null values rather than assuming no unpushed work. Preserve unknown/partial states through service, history and UI consumers. Source and activity counting methods identify their semantics; a changed method invalidates reuse and can break size comparability. Measurement limits and activity reconstruction rules are in `repository-facts/measurements.md`.

## External Dependencies

Git supplies local facts; `gh` optionally supplies GitHub CI state and collaboration snapshots; `src/facts/github.rs` owns pull requests and issues. CI lookup runs alongside local collection and has its own deadline. It prefers an `origin` GitHub remote, reads the local remote HEAD for the default branch and falls back to the checked-out branch. Failed/unavailable `gh` remains unknown, and skipped CI is distinct from no workflows. No fetch updates remote-tracking information during observation.

GitHub collaboration uses independent, 20-second bounded GraphQL reads per item kind. It pages at most 1,000 open items and retains the 100 most recently updated closed/merged items, with explicit coverage flags and exact open totals. Missing items never prove closure. The service retains omitted observed items until both explicit reading and Card review have consumed them; the window marks their current state as unverified. Per-kind failed/skipped lookups retain a marked `last_success` only for the same remote; retrieval times and failures stay outside semantic reading/freshness evidence. Observed semantic items are saved in the Card basis; `github_changed` is independent of the local repository fingerprint. `--no-ci` (alias `--offline`) skips all GitHub reads.

Remote URL user-info is stripped before storing the remote list. Keep credentials out of facts and error payloads when extending external-command output handling.

## Constraints & Gotchas

`tests/facts.rs` owns real temporary-repository contracts, including unchanged index state, unborn branches, linked checkouts, same-sized dirty edits, collisions and equivalence between reused/full measurements. Local unit contracts cover subprocess containment, porcelain records, CI parsing and a controlled HEAD/branch mutation at collection's final identity checkpoint. Extend the owning behavior test rather than adding tests that only mirror helpers.

Use the fixed test date and isolated fixture setup from `tests/common/mod.rs` and `development.md`. Temporary non-repositories must not discover a parent checkout through Git traversal. Fixture Git writes create test inputs; they are not permission for the production collector to mutate watched repositories.

## References

Read these only when your task matches - not by default.

- Changing code/activity counting, cache reuse, worktree measurement or subprocess behavior -> `repository-facts/measurements.md`
- Changing refresh selection, due detection or statistics comparisons -> `application.md`
- Changing retained observations, deduplication or migration -> `persistence.md`
- Changing exposed fact meanings or due reasons agents consume -> `agent-interface.md`
- Building tests or creating isolated repository fixtures -> `development.md`
