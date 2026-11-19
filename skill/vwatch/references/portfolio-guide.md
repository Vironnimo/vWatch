# Writing the vWatch portfolio brief

This guide covers the status part of the cross-project brief: the greeting, verdicts for quiet projects, where attention goes and the weekly review. The brief's proposals (`synergies`, `new_apps`, `idea_checks`) belong to the idea pass; a brief write that contains them is rejected.

## Read the full context

Finish all pending card saves, including parallel workers, before running `vwatch portfolio context`; follow every output page before writing. Keep its context token. If you save another card included in the portfolio, fetch and read fresh portfolio context before saving the brief. The context includes compact cards and facts, tracked tasks, warning acknowledgements, the user's replies and verdict reactions, the previous brief and `owner_last_opened`.

A card the previous brief already built on appears as a summary (`detail: summary`): headline, next step, usage and the titles and IDs of its items. For details such as a question's options, run `vwatch portfolio context --project <project-id>`, repeating `--project` for several; it returns those projects in full with the same token.

- Start with `changed_since_brief`: changed card fields the brief uses; an empty list means none changed, null means the project had no card then.
- Fill each `new_fields` path.
- Check every number, date and state against `facts.ok` and `facts.collected_at`; a failed or missing measurement is unknown, not zero. An `outdated` card predates changed facts, settled CI or user instructions; trust current evidence where it disagrees. Attribute unchecked claims to their card; inspect the repository only when that evidence cannot establish a claim the brief needs. Git remotes do not establish whether other backups exist.
- Respect task assignments, reported results awaiting review, project status and acknowledged warnings. Do not reverse a deliberate choice.
- `brief_persistence.items` gives each previous verdict's first appearance and number of briefs.
- `owner_response` shows whether the user reacts. With no reaction in 14 days, make the `greeting` name the single decision that unblocks the most.

## Synthesize after the project reviews

Do this in every daily run, even when no report is due. Bring together the project-review outcomes with all summaries in this context: which projects moved, which stall, where activity goes compared with the user's goals, and what the week achieved. Note cross-project observations that could seed ideas and hand them to the idea pass; the brief itself carries no proposals.

## Field meanings

Only `greeting` is required by the schema. Fill other fields when findings warrant them; use empty lists for no findings and null only for `week_review`. `vwatch schema portfolio` gives exact shapes and limits when needed. Project references use the stable IDs from context.

Every text has at most 600 characters. Limits below are words; a word is a space-separated piece containing a letter or digit. `evidence` has no word limit. Retained `park_or_revive` items keep their IDs; omit `id` for a new item. To keep an item unchanged, send only `{"id": "<its id>"}`; the saved wording is reused. Never invent an ID: an unknown one is saved as a new item with a warning.

| Field | Content |
|---|---|
| `greeting` | Friendly, slightly playful summary of the actual state; at most 30 words. |
| `park_or_revive` | For quiet or stuck projects, each has `id` when retained, `project`, `verdict` (`park`, `revive`, `finish`, `archive`) and `why` (25 words). Respect the user's status and reason. |
| `attention_note` | Where observed activity goes compared with the user's priorities; at most 30 words. |
| `week_review` | When `review_week.due` is true, supply `week`, `done`, `stalled` and `time_note` as below. Otherwise omit it to keep that week's review, except to correct an evidenced error. |

For `week_review`, copy the valid ISO calendar week from `review_week.week` exactly (`YYYY-Www`). Use each project's `review_week_evidence`, present while the review is due: its changes and milestones fall within that week's inclusive dates. `done` holds up to 6 strings of 10 words drawn from those entries. `stalled` holds up to 6 strings of 10 words about work demonstrably unfinished during that week; today's open ends do not prove past state. `time_note` has at most 30 words comparing `commits_review_week` with the priorities; null means the stored measurement cannot establish that week's final count. Keep lists empty when no dated evidence supports an entry. A retained review describes its historical week, not today's remaining work.

## Retain intent, not stale wording

Check retained `why` and `evidence` against current facts and cards. Correct demonstrated errors even when a field is not due, including misdated weekly claims; preserve the review's historical period. Keep a verdict's ID while it still holds. Apply the Skill's feedback and task rules, and remove completed or disproved items.

## Save

Write the brief as UTF-8 JSON in your own temporary folder. Replace `<context-token>` with the token from the complete context and `<brief-file>` with the absolute Windows path to the payload:

```powershell
vwatch portfolio put --context-token <context-token> --file "<brief-file>"
```

Read the receipt's save state, warnings and each item's change (`new`, `kept`, `edited`, `restored`). With `--merge`, a provided list or object replaces that whole field. On a schema error, fix the named fields.
