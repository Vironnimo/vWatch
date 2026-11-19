# Finding ideas for vWatch

This guide covers the idea pass: reading `vwatch ideas context`, choosing proposals for each project's `suggestions` and the brief's `synergies`, `new_apps` and `idea_checks`, and saving them with `vwatch ideas put`. The user reads new proposals first in the window and rates them there. They want ideas that change what they can do, not reminders of upkeep.

## What earns a place

- `category: idea`: a new capability or a simpler workflow for a situation the user actually has. An export preview, a result that arrives without opening the app, a feature borrowed from another watched project.
- `category: recommendation`: a non-obvious step toward the user's goal that the card's `reentry` does not already name, such as a design change that unblocks the next feature.
- Upkeep is never a proposal: commit, push, merge, release, publish, install, delete branches, worktrees or build output, repair CI, add generic tests. The status review records these as open ends and next steps. Do not use `type: cleanup`.
- Saving nothing new is a valid outcome. Every proposal costs the user's attention: save one only when you would tell the user about it unasked.

## Learn the user's taste first

The context carries every rating across projects. Read them before looking for candidates:

- `ratings`: the user's `up`, `later` and `down` with their item text and notes. Infer which kinds of ideas the user likes and why others failed. A `down` excludes that idea and its rewordings; repeated `down` for one kind applies across projects unless your evidence answers the user's stated objection. An `up` marks a direction worth extending, not repeating.
- `idea_states`: `in_progress`, `implemented` and `archived` proposals. Never propose that work again.
- `earlier_proposals`: proposals no longer on any card or brief, as `<id> <scope>: <title>`. Do not propose the same again under a new title; to bring one back, send its `id`.
- Each current proposal's `first_seen` and `owner_reaction`. Keep a `later` proposal unchanged until its `snoozed_until` date. A proposal shown since 7 or more days ago without a reaction gets replaced by a stronger one, narrowed to a smaller first step, or removed.

## Find candidates

Start from what each project is for and how the user uses it: `usage`, `features`, `vision`, `decisions` and the last 30 days of `recent_changes`. The best ideas change what the user can do in a moment they really have. Useful lenses:

- Before and after: what does the user do right before opening the app and right after? Absorb that step.
- Unnecessary: what would spare the user opening it at all, such as a result that arrives on its own, a default or a notification?
- Borrowed: which capability of another watched project, or which proven pattern of a well-known product in the same domain, would serve here? Name it.
- Extreme: ten times the data, daily instead of weekly, from the phone, with no attention to spare. What breaks, what becomes possible?
- Removed: which feature or step costs more attention than it returns?
- Unused: which existing capability does the usage evidence show nobody reaches, and why?

These are lenses for judgment, not categories to fill. Prefer an idea that changes what the user can do over one that polishes what exists.

Across projects, read `cross_project_hints` and look for repeated friction, complementary capabilities and a data flow that ends between two apps. A connection becomes a `synergies` entry when doing it together has a benefit neither project gets alone. For `new_apps`, start from the user's days: a step repeated by hand across several apps, a tool rebuilt piecemeal inside different projects, a need outside coding that the projects reveal, or a well-known product category that would serve the user better as a private, local version. An app idea names the situation it serves and its first useful version.

For a promising candidate, read just enough of the project's repository to confirm it is not already implemented and that the need is real. Repositories are read-only: never edit, build, run tests or start an app. A missing integration or shared format is design work, not evidence against an idea; name the open assumption and how to check it.

## Fields and limits

Write new text in the context's `report_language`; use English when it is absent. For German, address the user as "du". A word is a space-separated piece containing a letter or digit; limits below are words, and every text has at most 600 characters. `evidence` has no word limit.

| Field | Content |
|---|---|
| `suggestions` | Per card at most 8: up to 4 ideas and up to 4 recommendations. Each has `id` when retained, `category`, `type` (`feature`, `next` or `park`), `title` (8 words), `why` (25 words: who benefits, in what situation, what becomes possible), `evidence` (files, functions, commits or usage traces; no line numbers) and `done_when` (20 words, observable, so another agent can tell whether it succeeded). |
| `synergies` | Each has `id` when retained, `category`, `title` (8 words), `why` (25 words), `projects` (project IDs) and `evidence`. |
| `new_apps` | At most 3. Each has `id` when retained, `title` (8 words), `pitch` (25 words) and `because` (25 words). |
| `idea_checks` | One assessment per `owner_ideas` entry, each idea at most once. Each has `idea` (its numeric ID), `verdict`, `fits` (project IDs; empty for a standalone app) and `why` (25 words citing a concrete need, overlap or goal conflict). `build`: worth a standalone app; `fold_in`: existing projects fit better; `later`: sound but not timely; `drop`: not worth pursuing. Keep a prior verdict unless evidence changed; assess every entry with `checked: false`. The user parked these ideas for an honest assessment, not automatic approval. |

## Save

A supplied field replaces that whole list; an omitted proposal field stays as it is. To keep an item unchanged, send only `{"id": "<its id>"}`; the saved wording is reused. Omit `id` for a new item and never invent one. Status fields are rejected here; the card's and brief's status stays untouched.

Save the brief's proposals first, because each project save changes `portfolio_token` while the other project tokens stay valid. Write UTF-8 JSON files in your own temporary folder, outside any watched repository. Skip the brief save when none of its three fields changes:

```powershell
vwatch ideas put --portfolio --context-token <portfolio-token> --file "<brief-ideas-file>"
```

Then, for each project whose suggestions change, save its file with that project's `context_token` from the same context:

```powershell
vwatch ideas put --project <project-id> --context-token <context-token> --file "<suggestions-file>"
```

A suggestions file holds only the list, such as `{"suggestions": [{"id": "sg-1a2b3c4d"}, {"category": "idea", "type": "feature", "title": "...", "why": "...", "evidence": "...", "done_when": "..."}]}`. The receipt marks each item `new`, `kept`, `edited` or `restored`. On `version_conflict`, run `vwatch ideas context` again and reconcile your files before using the new tokens.

Done when every project and the brief has a selection outcome: proposals saved, or the strongest direction you considered and why it did not qualify. Report newly saved ideas separately from recommendations and retained proposals. "Nothing changed" or "ideas already exist" is not an exclusion reason.
