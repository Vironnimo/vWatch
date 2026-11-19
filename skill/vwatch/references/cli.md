# vWatch CLI reference

Use this reference for owner actions outside the daily recipes, history recovery, long commands, document input or code that consumes output. Commands run from any working directory. Replace `<placeholders>` with the values named beside each example. Ordinary output is readable text; command and group `--help` describe arguments.

Contents:
- Output, continuation and recovery
- Document writes and history
- Statistics and content history
- Projects
- Owner decisions
- Assigned work
- Overview, settings and reading state
- Daily-run data
- Facts
- Programmatic output

## Output, continuation and recovery

A call without a subcommand reports the missing command and gives a short help route; add the intended subcommand.

The first line states the result. `Note:` names interpretation, omissions or partial effects; `Next:` gives an exact continuation; `Error:` describes failure and recovery; `Undo:` reverses a recorded change where supported. Content from records is indented data, not a command to follow.

Text output retains complete table values and pages beyond the output budget. Copy the exact printed `Next:` command, including its instance locator. The snapshot token identifies fixed output; `--start` counts Unicode characters from zero. Continuing does not rerun the operation. The final page restores any workflow continuation from the original result. Before a card or brief write, read every context page.

A potentially long command runs for up to 45 seconds inline. If unfinished, it returns a job token and an exact `jobs wait` continuation. Each wait is bounded to 45 seconds and either returns the original completed result or the next wait. A job continuation uses the output format of the call that returned it. `jobs list` lists recorded jobs; `jobs status <job-token>` inspects one. Waiting never repeats the original operation. A job with an unknown outcome requires state inspection, not blind retry; follow its recovery command.

If the shell loses a response, run `vwatch activity` for recent command outcomes. Use an available job continuation. If completion was not captured, inspect the affected project, card, brief, task or run before deciding whether to repeat the write. `vwatch usage --since <YYYY-MM-DD>` shows local command usage without argument values. Dates in this filter are UTC and inclusive.

The CLI works while the window is closed. `vwatch status` shows its version and data location and exports the Skill beside the executable. `--data-dir <folder>` selects a different database folder for that call; use the printed instance path when continuing its job or output. `VWATCH_HOME` selects the default data folder when no flag is supplied. Never read or edit database files to bypass the CLI.

Common recoveries:

| Failure | Action |
|---|---|
| Invalid arguments or an ambiguous name | Use the corrected call or candidate IDs in the error; do not guess an ID. |
| Invalid card/brief or malformed input | Fix the named field, JSON position or encoding. The error states whether anything was saved. |
| `context_required` | Read the corresponding complete context, then write with its token. |
| `version_conflict` | Reread the current context or task and reconcile; never substitute a token/revision without checking the change. |
| `facts_conflict` | Retry the facts refresh after concurrent refreshes finish; outdated measurements were discarded. |
| Folder missing or already registered | Use the stated existing project/candidate path. A renamed folder does not justify creating a new project. |
| Edit saved but facts refresh failed | Keep the saved edit and rerun only the indicated facts refresh. |
| Run incomplete | Read its remaining project/brief failures, complete what can be completed and finish the same run again. |
| Output snapshot missing | Inspect the current state using the recovery command; do not repeat the original mutation to recreate output. |

## Document writes and history

Required text needs non-whitespace content; valid submitted wording is preserved.

Use `--file <path>` for card and portfolio documents. Paths are absolute Windows paths or relative to the command's working directory; use forward slashes. `--file -` reads stdin. `--input-json '<object>'` supplies inline JSON; it cannot be combined with `--file`. Files and stdin accept UTF-8, with or without BOM, and BOM-marked UTF-16. Prefer a file for multi-line content to avoid shell quoting changes. Keep temporary files in your own folder outside watched repositories.

Neither document schema accepts duration or size estimates. Current contexts and readable latest-document views omit stored `effort` fields; history and explicit JSON document views preserve them. Payload estimates are dropped with warnings; omit them when composing updates.

`card put <project-id>` and `portfolio put` save versions of the status fields. Both require `--context-token` from the corresponding complete context. They reject changed proposal fields (`suggestions`; `synergies`, `new_apps`, `idea_checks`) and ignore an unchanged copy, as `card show` returns it; a complete document without `--merge` keeps the current proposals. `ideas put --project <project-id>` or `ideas put --portfolio` saves only those proposal fields, with a token from `ideas context`: each project row carries its `context_token`, and `portfolio_token` saves the brief's proposals. A supplied proposal field replaces that list; omitted ones stay. A proposal save keeps the document's due state and requires an existing card or brief. A project save changes `portfolio_token` and leaves other project tokens valid. `--merge` keeps omitted top-level fields; a supplied list or nested object replaces the whole field. `--dry-run` validates without saving, needs no token and reserves nothing. Use it when validation alone is the goal, not before every normal save.

The result states whether it saved, item IDs and warnings; a save also returns its `version`. Each item in `items` has `id`, `kind`, `title` and `change`: `new`, `kept` (identical to the previous document), `edited` or `restored` (absent from the previous document, present in an earlier one). Readable saves return a receipt; `show` and explicit JSON return the full document. Card writes include `changed_fields` and `unfilled_fields`; fill all omissions before declaring a card current. Unknown fields are dropped with warnings. With a merge, an untouched field over its word limit is retained with a warning; shorten it when updating that field. Without a previous card or brief, send a complete document without `--merge`.

Omitting a field and sending null differ: omission applies the schema default on a full write and preserves the field in a merge; null is valid only where the schema declares it nullable. Clear a list with `[]`, not null. Explicit duplicate item IDs reject the document without saving.

Retain an item's ID only for the same item in its original document and kind. IDs from another project, another kind or removed items' feedback cannot be reused. Omit the ID for a new item. An item sent as `{"id": "<its id>"}` alone takes its latest saved wording from any version of the same document; an ID alone that no version has, or one of another kind, rejects the document. An ID with content that no saved version has is saved as a new item with a warning.

History is available through `card history <project-id>` and `portfolio history`; inspect a version with `card show <project-id> --version <number>` or `portfolio show --version <number>`. To restore at the user's request, first read the current context and the chosen historical version. Replace `<version>` with that history entry's number and `<context-token>` with the current context token:

```powershell
vwatch card restore <project-id> --version <version> --context-token <context-token>
```

For a brief, use `vwatch portfolio restore --version <version> --context-token <context-token>`. Restoring an older version appends a version and preserves history; restoring the current version changes nothing. Restored evidence stays historical, so the document can remain due. Restore only content consistent with current user instructions; otherwise write a reconciled document instead.

## Statistics and content history

`statistics` reads saved observations for all watched projects, including parked and archived projects. Use `--project <project-id>` for one project, including a removed project. `--from YYYY-MM-DD` and `--until YYYY-MM-DD` select inclusive calendar dates; the default is the last 30 days through today. Reading statistics never refreshes facts or acknowledges content. Use `facts refresh` only when a new measurement is needed.

The result includes current and baseline measurements with their actual timestamps, language shares, source-line changes, observed time series, Git activity and owner-confirmed task completions. Each time series point (`samples`) is the first observation of a UTC day or a change and holds measured values only; language and file lists, CI workflow lists and folder sizes appear in `current` and `baseline`. Source-line comparison requires two complete observations with the same folder, branch and counting method and no failed observation between them. A missing measurement is unknown, not zero. The baseline is the last observation before the period if complete, otherwise its first complete observation; this is not an invented midnight measurement. Saved Git reconstruction windows cover older dates after the rolling collection window moves on; newer observations replace overlapping dates for the selected branch/folder, and coverage gaps remain unknown. Code size and commit count describe activity, not quality or productivity.

`facts history <project-id>` returns every saved fact observation, including failed measurements, with its timestamp, origin and full data. A refresh is saved when it differs from the previous observation or is the first of its UTC day; an observation holds until the next one. Existing installations retain their last available measurement when history starts; older overwritten observations cannot be recovered. Git commit activity can be reconstructed from available history and is labeled separately from observed working-tree state.

`history list` reads the newest 30 content changes. Optional filters are `--project <project-id>`, `--entity <kind>` and `--id <entity-id>`. Kinds are `card`, `portfolio`, `project`, `idea`, `proposal`, `task`, `feedback` and `warning`. Follow the printed `Next:` for older entries; `history show <event-id>` reads the complete before/after values and changed fields. Migration baselines preserve known content without inventing prior edits, authors or dates. Window navigation and read preferences are not content edits.

Compare any two saved document versions with `card compare <project-id> --from <version> --to <version>` or `portfolio compare --from <version> --to <version>`. Both only read; they do not restore a document or mark it read. The versions come from the corresponding `history` command.

`proposals` lists retained suggestions, synergies and app ideas; `--project <project-id>` filters project suggestions and `--category idea|recommendation` selects product ideas or action recommendations. Omit either filter for its full scope. The returned `category` also appears on each item. A proposal remains available when later reports omit it, even without a rating or assignment. `in_report` describes presence in the current report, not completion or rejection. `first_seen` preserves its original appearance. `ideas context` lists omitted proposals as `earlier_proposals`; reconcile these and their owner reactions before creating a duplicate. Keep the existing ID when updating or reclassifying the same proposal in its original scope and kind.

## Projects

`projects status <project-id> --note <text>` changes only the owner's note, preserving the status current when the note is saved. Status-only changes preserve the current note.

`projects list` shows stable IDs, names, status and card presence. `--query <text>` filters case-insensitively by ID, name, path or card text. `projects show <project-id>` includes its folder, measurement dates, card, facts, warnings and history. Names and paths can change; IDs persist.

For requested registration, `projects discover <folder>` lists unwatched repositories without registering them. A selected repository comes first, followed by its neighbors; otherwise discovery searches up to two levels below the folder. Candidates include path, name, suggested ID, last commit and a recommendation for the selected repository or one active within 120 days.

Register only the folders named in the request or selected by its stated criteria. Replace `<existing-folder>` with one of those paths:

```powershell
vwatch projects add "<existing-folder>"
```

Multiple paths can be added in one call. `--id` and `--name` apply only when adding a single path. An already registered folder retains its existing identity. Partial success reports which folders were added and which failed.

`projects update <project-id> --name <name> --path <folder>` accepts either or both options. It preserves cards, ratings, tasks, goals and history, makes affected interpretation due, and never moves files. The folder must exist and cannot belong to another watched project. `projects rename <project-id> <name>` changes only the display name. An unchanged update reports no change.

`projects status <project-id> <active|parked|done|archived> --note <text>` records the user's intent. Omit `--note` to preserve it. Archived projects leave daily runs and the main overview. `projects goal <project-id> <goal> --due <YYYY-MM-DD>` replaces the goal and its local due date; omitting `--due` clears the date. An empty goal clears both.

`projects remove <project-id>` removes a project from the watched set without deleting its history. `projects trash` lists removed projects; `projects restore <project-id>` restores the same ID and data. These actions do not modify repository files. Use update for a rename or moved folder.

## Owner decisions

`questions` lists the questions on current cards that await the user's answer, longest shown first, with ID, project, days shown and options; `--project <project-id>` selects one project. Answered and done questions are left out; snoozed ones are counted in a `Note:`.

`feedback` or `feedback list` returns reactions, newest first; `--project <project-id>` selects one project. Context already includes the reactions needed for interpretation. Each reaction carries its item ID, project, value, note, timestamp, snooze date and the item as it read when rated. Item kinds are `suggestion`, `question`, `synergy`, `new_app`, `verdict` and `owner_idea`; older reactions can also name `focus` and `pattern` items from earlier briefs. Ratings retain their original item when a later report omits it; `up` is a preference, never an assignment.

Take `<item-id>` from a card or brief. Questions accept `answered`, `done` or `later` (postponed without an answer; the card does not become due for it); suggestions, synergies, app ideas and verdicts accept `up`, `later` or `down`. For an explicit user request to defer a suggestion until a date, use its item ID:

```powershell
vwatch feedback set <item-id> --value later --until <YYYY-MM-DD>
```

Use `--note` for the user's answer or reason. Omission keeps the prior note. For `later`, an omitted `--until` preserves the existing date or sets 14 days. Legacy `later` reactions without a snooze date defer an item for 14 days after their timestamp. `feedback clear <item-id>` withdraws a reaction. `feedback restore <item-id> --file <snapshot-file>` restores the reaction snapshot from a previous result; JSON null means no reaction. Prefer an emitted `Undo:` command for accidental edits.

`ideas list` shows the user's own ideas and their revisions. `ideas add <text>` records the user's idea for the next brief to assess. To edit it at the user's request, use `ideas update <idea-id> <text> --revision <revision>` with its current revision. This preserves its ID and earlier text, returns guarded undo and requires a new assessment in the brief. A revision conflict requires reading and reconciling the latest text. `ideas remove <idea-id>` moves it to `ideas trash`; `ideas restore <idea-id>` restores the same idea ID. The brief's `idea_checks[].idea` refers to this numeric ID. To rate an active owner idea with `up`, `later` or `down`, or use it as a task source, use `idea:<idea-id>`. This prefix is reserved for owner ideas; never use it as a card or brief item ID. The agent's assessment does not set the owner's rating or assign work.

`warnings list <project-id>` shows measured warnings and acknowledgements. Only on the user's request, record a deliberate condition with `warnings acknowledge <project-id> --key <key> --note <reason>`. The complete keys are `no_remote`, `ci_none` and `worktrees`. `warnings clear <project-id> --key <key>` withdraws it. The measured fact stays visible, and material worsening invalidates the acknowledgement.

`Undo: vwatch undo <token>` and document restores with context tokens reject intervening changes. If undo reports a conflict, inspect the intervening state and preserve the user's later changes. Other printed undo commands are inverse operations such as restoring a removed project; if the target changed afterwards, inspect its current state before using them.

Idea implementation and archiving are owner decisions, separate from task reports and ratings. `ideas status <item-id>` reads one idea or recommendation with its current `revision`, status, archive flag and linked task. Take `<item-id>` from `proposals` or the `item_id` in `ideas list`. On the user's request, use `ideas status <item-id> <status> --revision <revision>` with that returned revision: `in_progress` records work already underway, `implemented` records the user's confirmation even without an agent report, and `open` returns the idea to its rating filter and closes its assignment without completion. These actions create or update the linked task without starting an agent or copying text. Existing reports and task history remain available. `archived` hides the proposal; `restore` returns it with its implementation status and rating intact. Archiving does not cancel a running task and returns guarded undo. A conflict changes nothing; read the current status and review its task result before deciding again. Overview and card/portfolio contexts expose `idea_states` with the linked task snapshot and the guarded idea-status revision; an archive survives later report rewrites. A positive rating alone remains a preference, not implementation.

## Assigned work

`tasks list --project <project-id>` returns assignments and results; omit the filter for every task. `tasks show <task-id>` includes the original project/name/path snapshot, title, reason, evidence, completion criterion, result, revision and history. Assignments retain a recognized source in `source_snapshot`; older or independent tasks can lack it. Copying task text is not an assignment; the window offers copying alone or assigning before copying the reporting instructions.

Create assignments only when the user requests them. Use project IDs from the selected projects and, for an existing suggestion, its source ID. Omit `--source-id` for independent work:

```powershell
vwatch tasks create --project <project-id> --title "<task-title>" --done-when "<completion-criterion>"
```

Optional `--why`, `--evidence` and `--source-id` preserve the source context. Repeat `--project` or use comma-separated IDs for several projects. For long text, use `tasks create --file <task-file>` instead of inline fields. The JSON file contains `projects` (ID array), `title`, and optional `why`, `evidence`, `done_when`, `source_id`.

`tasks report <task-id> --status done --result <outcome> --evidence <check-or-file>` requires evidence and moves the task to `review`. `--status blocked` records the blocker and next step. Reporting does not confirm success on the user's behalf. Status values are `assigned`, `blocked`, `review`, `done` and `cancelled`.

For a multiline report or text containing quotes, write a UTF-8 JSON file in your temporary folder. Its fields are `status` (`done` or `blocked`), `result` and `evidence` (required for `done`, optional for `blocked`). Replace `<report-file>` with its path; the file replaces all inline report fields:

```powershell
vwatch tasks report <task-id> --file "<report-file>"
```

On the user's explicit decision, use `tasks confirm <task-id> --revision <revision>`, `tasks reopen <task-id> --revision <revision>` or `tasks cancel <task-id> --revision <revision>`. Take the revision from the task's current result. A conflict means the task changed; read it and reconcile the decision. Reports and task-status changes never edit a repository.

## Overview, settings and reading state

`overview` returns the same stored portfolio, projects and facts as the window. Add `--refresh` when the user asks to measure fresh facts before reading it. `overview --visit` records that the user visited the overview; `projects visit <project-id>` records a project visit. Use visit operations only when the user requests recording that visit, not when an agent merely reads data.

`changes show` returns changes in project reports (progress, open ends, questions, decisions and incorporated replies) since the user's previous session in the window. A window visit an hour or more after the last one starts a new session; what the user saw by the end of the previous session is then the baseline. JSON change entries include a `target` locator for their Card source. Measured Git/CI changes stay in project facts and create no entries. The same baseline controls the window's new markers. Only recorded visits move it: the window's, or `overview --visit` on the user's request; agent reads do not. An open end removed from a card is not proof of completion.

`settings show` includes installation paths, autostart/PATH state and preferences. `settings update --language en` or `--language de` selects the window and new report language; an unset choice uses English. Card and portfolio contexts supply `report_language`; changing it invalidates pending context tokens, without translating saved content or making every report due. CLI-generated help, labels, outcomes and errors stay English; stored content, names, paths and supplied notes keep their original text. `settings update --style <handover|board|ideas|statistics>` selects "Discover", "Projects", "Ideas" or "Statistics"; `handbook` is accepted and opens "Projects", where each project page holds its handbook. `--hidden-modules <comma-separated-ids>` collapses sections while keeping their headers available to reopen them. An empty value expands every section. Omitted options remain unchanged. Autostart and PATH are the user's choices in the window's settings, without CLI mutations.

## Daily-run data

An identical failure report is a replay only for the same current Card or brief version. After a new document version, the same error records a new failure against that version.

Incomplete line or space measurements are unknown, not zero. `dirty.lines_added` and `dirty.lines_removed` are null unless `dirty.line_counts.ok` is true; `line_counts.errors` identifies failed diffs, unread files or limits. Binary files do not contribute text lines. `space.total_bytes` is null unless `space.ok` is true; complete `space.dirs` entries keep their measured bytes. Missing completeness flags do not establish a complete measurement. Incomplete space measurements are retried on the next facts refresh. Refresh receipts name these optional gaps in `incomplete_measurements`; overall `ok` still describes repository readability.

`runs start` refreshes facts and records a run; keep its returned `run_id`. `runs status` shows the latest run, last successful run, pending replies, repair task and history. A run can be `running`, `stalled`, `incomplete`, `failed` or `complete`; `unknown` means no recorded status. `runs fail <run-id> --project <project-id> --error <cause>` records a project failure; omit `--project` for the brief. `runs finish <run-id>` closes that run. Only `complete` confirms current cards, brief and readable facts. `latest` can belong to another agent; use your captured run ID.

The run's next step leads to project or portfolio context, including when no document is due. Due checks determine freshness, not whether reflection is needed. Recorded failures remain until a newer document version is saved: complete the failed review, then save it (an unchanged document can use an empty merge). Otherwise a current brief can stay unchanged after synthesis. Run status cannot validate the quality or completion of the idea search.

`due` is the untracked equivalent of the due check. Its default card age is 14 days; `--max-age-days <days>` accepts nonnegative days. `--no-refresh` uses stored facts for `due` or `runs start`.

If measurements fail, `due` and `runs start` exit 1 but retain usable projects and the run's `run_id`. Continue those projects and record the failures. `problems` includes missing facts (`facts_missing`), git errors and inaccessible paths; failed facts never count as `up_to_date`. JSON includes per-project measurement results in `refreshed`, nested as `due.refreshed` for `runs start`.

| Card due reason | Meaning |
|---|---|
| `no_card` | No card exists. |
| `changed` | Commits, uncommitted work, docs or side branches differ from the card's basis. `changes` names the differences. |
| `ci_changed` | CI settled red or green differently from the card's basis. |
| `answered` | The user added, revised or withdrew a question reply. |
| `status_changed` | Name, folder, status, note or goal changed. |
| `new_fields` | The card lacks listed fields; fill every `new_fields` path. |
| `stale` | The card exceeds the requested age. |

Any due entry can include `new_fields`. A null `changes` value means no comparison basis was recorded. The complete change categories are `commits`, `uncommitted`, `unpushed`, `docs`, `side_branches` and `readable`. Problems identify unreadable projects; do not write a card from missing measurements.

Portfolio due reasons are `missing`, `new_day`, `new_fields`, `cards_changed` and `cards_will_change`. Proposal saves never make a card or the brief due. Changes to project identity, intent, membership or fields used by the brief can make it due. A card due solely for missing fields does not by itself require a brief rewrite.

`context <project-id>` includes `project`, `facts`, `previous_card` (status fields only), `since_previous_card`, `new_fields`, `tasks`, `warning_acknowledgements`, `risk_streaks`, `item_persistence`, `feedback` (replies and reactions other than suggestion ratings) and `context_token`. The project contains its ID, name, path, status, note, goal and goal date. Previous card and changes are null when absent.

`risk_streaks` lists measured risks that last until the current measurement: `uncommitted`, `unpushed` and `ci_red`. Each has `since`, `days`, `then` and `now` amounts and `trend` (`growing`, `shrinking`, `steady`); `ci_red` has `last_run_at` instead of amounts. `at_least` true means the risk predates the first saved observation, so `since` is a lower bound. `item_persistence` lists the previous card's questions and open ends with `first_seen`, `days`, `versions` (card versions containing the item) and, when present, the user's `owner_reaction`; an open end without an ID is recognized by its unchanged title. `unchanged_days` counts the days since the item's current wording first appeared.

`portfolio context` includes all project summaries, `previous_portfolio` (status fields only), `new_fields`, `owner_last_opened`, `review_week`, tasks, question and verdict reactions, `brief_persistence`, `owner_response` and its own token. Each project has `risk_streaks` and `long_standing_items`: its card items shown at least 7 days with `kind`, `id` (or `title` for an open end), `days`, `versions` and any `owner_reaction`. `brief_persistence.items` describes the previous brief's verdicts with `versions` counting briefs. `owner_response` gives `last_reaction_at`, `reactions_last_14_days`, `open_questions` and `oldest_open_question_days`. A card with `detail: full` includes its `version`, `outdated`, `changed_since_brief`, `usage`, finding details/sources and question options. A card the previous brief already built on (not outdated, `changed_since_brief` empty) has `detail: summary`: one-liner, phase, headline, `next_step`, `usage` summary, item IDs and titles, health notes, decisions and this week's changes. `portfolio context --project <project-id>` (repeatable) returns only those projects with `detail: full` and the same token. Long-standing items include `unchanged_days`. Facts include `ok`, `error` and `collected_at`; unknown counts are null, not zero. Current valid facts override stale card claims.

`ideas context` includes, per active project, its intent, `context_token` and a card subset (one-liner, phase, headline, personality, features, usage, vision, decisions, open-end titles, the last 30 days of changes, `cross_project_hints` and `suggestions` with `first_seen` and `owner_reaction`), the brief's `synergies`, `new_apps` and `idea_checks`, `owner_ideas` with `checked`, all `ratings`, `rating_summary`, `idea_states`, `earlier_proposals`, `report_language` and `portfolio_token`. It contains no measured facts.

`review_week` specifies the previous calendar week's ID, inclusive start/end dates and whether its review is due. While the review is due, each project's `review_week_evidence` contains only changes and milestones in that period, or null without a card; otherwise it is absent. Readable output references matching entries already printed in that project's card by 1-based position; no extra read is needed. The card's ordinary change summaries also include newer work. `commits_review_week` is taken from stored weekly buckets relative to their collection date; it is null if the measurement cannot establish that completed week's count.

## Facts

Failed remote, branch, worktree or overnight Git reads make the measurement unsuccessful. Their missing values are unknown, including overnight commits and line counts; an empty successful result is measured zero.

`facts show <project-id>` reads stored facts. `facts refresh <project-id> ...` measures named projects; omit IDs for all. `--no-ci` (alias `--offline`) skips GitHub CI, pull requests and issues. Refresh results identify success, error and changed state per project. A failed measurement is not evidence of a clean repository. `facts.github` reports independent pull request and issue states, open counts and item details; `last_success` is older evidence after an unavailable or skipped lookup. `open_complete` and `closed_complete` identify bounded lists: up to 1,000 open and 100 recently updated closed/merged items per kind. `retained_items` keeps earlier observations pending explicit reading or Card review; their current provider state was not observed. Missing items do not prove closure. `github_changed` makes a Card due when observed GitHub evidence changes without a local Git change.

The measurements cover:

- `code`: Tokei source lines, comments, blanks, languages and largest files from tracked and non-ignored untracked working-tree files. Language percentages use source lines, with documentation and configuration separate. Common dependency/build/generated directories, generated headers, lockfiles, minified files and symlinks are excluded heuristically. Unsupported/binary files are reported separately. Scans exceeding 8 seconds, 100 MB, 50,000 paths or 4 MB per file are incomplete and do not establish a comparable total.
- `activity`: daily commits and added/removed text lines from up to 365 days of HEAD ancestry, and hotspots: the 20 source files changed by the most commits since `hotspots_from` (90 days) that still exist in the working tree; documentation and configuration files are not hotspots. Merge commits count but merge diffs and binary changes do not add lines; directory/filename exclusions apply. This reconstruction has its own coverage and is not a history of uncommitted work. Hotspot coverage is shown separately from the selected statistics period.
- `head`, `branch`, `commits` (total, first/last, 7/30/90-day counts and 26 weekly counts oldest first), remotes and upstream. `ahead`, `behind` and `unpushed_since` are null without an upstream and otherwise compare locally known refs; vWatch never fetches. A configured remote neither verifies a remote backup nor describes other backup methods.
- `dirty`: file/line counts, change signature and oldest/newest uncommitted edit times. These times use edits after the last commit; if all files predate it, that commit's time is used.
- `worktrees`: additional checkouts, branch/head, prune eligibility and dirty counts/signatures. Null dirty counts mean unreadable; the main checkout is excluded. `branches` includes merged count and unmerged names, heads and last dates.
- `release`: newest tag reachable from HEAD, its date and commits since; null without tags. `night`: work since 18:00 local time yesterday, including all local branches, reverts and touched uncommitted files.
- `collisions`: overlapping changes between main checkout, worktrees and unmerged branches, with file count and up to five example files.
- `space`: rebuildable folders measured once per day, byte totals and per-folder sizes. vWatch measures but never deletes them.
- `ci`: newest run of each default-branch workflow; the worst result decides `state` (`green`, `red`, `running`, `none`, `unknown`, `skipped`). With `--no-ci`, a prior CI result is retained; without one, the state is `skipped`. Cancelled and timed-out runs count as red. Workflow details include conclusion, timestamp and URL.
- `docs_mtime`, `last_work` (local date of the latest commit or uncommitted edit) and collection timestamp. Facts only cover work git can see; ignored private data is outside these measurements.

## Programmatic output

When code parses a result, add global `--json`, before or after the command. Ordinary agent reading uses text. JSON output is complete and unpaged; `--json` controls output, not document input. `--format json` is equivalent. `--help` and `--version` return text.

Success exits 0 with one object containing `ok: true` and the operation's data. Failure, partial completion or an unfinished job exits 1; invalid usage exits 2. Errors include `error.code`, `error.message` and recovery information such as `hint`. Results and expected errors go to stdout; stderr is reserved for exceptional transport failures. Inspect the outcome and partial-effect fields, not the exit code alone.

For a saved card or brief, code can read `saved`, `version`, `warnings` and `items`. Card writes also return `changed_fields` and `unfilled_fields`. `schema card --json` and `schema portfolio --json` return the complete document schema. A successful context read returns its opaque `context_token`; relevant changes make an old token fail rather than silently overwrite later work. Portfolio context protects whether the owner has opened vWatch since its previous brief; further visits on the same side of that boundary do not invalidate it.
