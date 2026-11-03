# Worktree Workflow

A larger or uncertain task runs in its own git worktree: a separate directory on its own branch, so several agents can work, commit and merge in parallel without touching each other or the primary checkout. Small, low-risk changes go directly on `main` instead (`AGENTS.md` -> Git).

## Create

From any checkout:

```bash
python scripts/worktree.py create <task-name>
```

It creates `.worktrees/<task-name>` on a new branch `<task-name>` from `main`, without a branch prefix, prepares an empty `.tmp/dev-instance`, runs the project's setup, and prints the absolute checkout, data and shared target paths. A task name describes the work, using lowercase letters, digits and hyphens. Failed setup removes the checkout and branch when only disposable output was produced; changed source or unknown ignored data remain with an explicit cleanup error.

Setup commands receive the task's `VWATCH_HOME`, overriding an inherited home so setup cannot accidentally target the installed instance.

The checkout marker and a matching record under the primary checkout's `.worktrees/.state/` establish ownership. The record survives directory removal, so a failed branch deletion or interrupted cleanup can be retried without reconstructing Git metadata. Existing script-created checkouts are validated against their marker, registered branch and repository before receiving a record.

## Work inside the worktree

The working directory decides which checkout a command acts on. Change into the printed path before you run anything, or use absolute paths and `git -C <path>`; a script path that points into the worktree does not make a process run there. Every subagent you delegate to gets the worktree path as its working directory and the instruction to stay inside it.

Commit inside the worktree as on `main`: one logical unit per commit, through the commit hook, once the tests covering the change pass.

## Merge

Once everything is committed:

```bash
python scripts/worktree.py merge <task-name>
```

No user confirmation is needed. Use a generous shell timeout: the command waits while another session's merge holds the merge lock. It then:

1. reports a conflict with `main` before touching anything;
2. makes the merge commit (`--no-ff`) in a private landing checkout, where the commit hook checks it;
3. fast-forwards `main` in the primary checkout to that commit, and remakes the merge when `main` moved meanwhile;
4. stops processes whose executable lives inside the verified task checkout, removes its disposable test data and generated output, removes the worktree, and deletes its merged branch.

It runs no tests; complete suites run through the local verification workflow (`push-workflow.md`). If the checked merge did not reach main, main remains unchanged. Exit 0 requires complete cleanup. A landed merge with incomplete cleanup prints `status: merged` (or `already-merged`), `cleanup: pending` and a recovery command, and exits 1; do not merge the changes again by hand. Retry `delete <task-name>` from the primary checkout, including when the directory or branch has already gone. The default merge message is `chore(merge): <task-name>`.

Disposable files are ignored files under `.tmp/`, `gen/` and `__pycache__/`. They include task-local test databases, WebView profiles, logs and generated schemas. Preserve any verification reports needed after the task outside the task checkout before merging. Other ignored data, modified or untracked source, and commits absent from `main` block normal cleanup. Directory links and embedded repositories always block recursive removal, including with `--force`.

## Conflicts

When the merge reports conflicts, `main` is unchanged. In your worktree, bring `main` into your branch, resolve, and commit:

```bash
git rebase main
```

Then run the merge again. When the merge commit fails the commit hook, the report names the problems: fix them in the worktree the same way and retry.

## Abandon

```bash
python scripts/worktree.py delete <task-name>
```

It refuses while the worktree has uncommitted changes, commits that `main` lacks, or non-disposable ignored files. Inspect and preserve needed files before using `--force`, which explicitly discards them. Force never overrides ownership or directory-link checks. If Git metadata is already missing, normal recovery removes only the recorded marker and known generated leftovers; new source files are preserved rather than discovered through the enclosing repository.

Windows cleanup retries transient locks and clears read-only attributes only on entries being removed. A failure while Git still registers the checkout stops removal; only verified deregistration allows normal cleanup to finish a partly removed directory. A shell can hold the final empty directory as its working directory. In that case the branch is removed, a hidden background helper waits up to five minutes for release, and the foreground command reports pending cleanup with exit 1. The helper checks directory identity and removes only that same empty directory; new files or a replacement directory are preserved. `delete` also remains a valid retry.

Merge and full-check temporary checkouts have their own ownership records and OS locks. `create`, `merge`, `delete` and `push.py` reclaim recorded leftovers whose process has ended, skipping active locks. Unrecorded directories are never swept based on their names. Failure to remove an owned private checkout is an error, not a successful cleanup.

## Gotchas

- **Stashes are shared by all worktrees.** An unqualified `git stash pop` can consume another session's stash. Set work aside with a temporary commit or a saved patch instead.
- **One branch per worktree.** A branch can be checked out in one worktree at a time; `create` always makes a fresh branch.
- **The primary checkout stays on `main`.** The merge refuses otherwise. Never switch it to another branch while sessions run.
- **Never hand-merge into `main`** while sessions run: all merges go through the merge command so the lock serializes them.
- **Uncommitted files are local.** Untracked plans and scratch files in a worktree are not visible in the primary checkout and disappear with the worktree.
- **A leading `cd <primary checkout> && ` may be dropped.** Claude Code removes a leading `cd <session directory> && ` as redundant, comparing against the session's recorded directory, which can lag behind the shell's actual directory right after a `cd` into or out of a worktree; the rest of the command then runs where the shell already is. Use absolute paths and `git -C <path>`, and check with `pwd` when it matters.
- **Never link folders between checkouts.** A junction or symlink from a worktree into another checkout (such as a shared `node_modules`) is followed by Git for Windows' `git worktree remove`, which deletes the target's contents. Each worktree installs its own dependencies.
- **Prefer merge and delete from the primary checkout.** Windows may keep an emptied directory until the shell leaves it. Pending empty-directory cleanup is automatic after release, or can be retried with normal `delete`; it does not require `--force`.

## Pre-existing external checkouts

A checkout created outside the project script has no project cleanup ownership; do not add a marker to make the script remove it. `worktree.py list` includes these external checkouts with `managed: False` and `cleanup: app-or-external`, so an empty script-owned list cannot hide them.

When the owner explicitly requests removal of a pre-existing external checkout, work from the primary checkout. Check uncommitted/untracked files and commits absent from `main`, preserve needed ignored files, and check for directory links and embedded repositories before removal. Use `git worktree remove` (with `--force` only for explicitly disposable contents), then `git branch -d` for its merged branch. If Git deregisters the checkout but leaves a directory behind, remove only the verified disposable remainder and report any blocked cleanup. Verify both `git worktree list` and the task branch before reporting completion. Script-created task checkouts use `create` -> `merge` (or `delete`) without an additional merge-only helper.
