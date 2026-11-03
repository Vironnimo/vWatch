#!/usr/bin/env python
"""Manage task worktrees so several agents can work and merge in parallel.

Commands (``.vorch/workflows/worktree-workflow.md`` describes the workflow):

- ``create <name>``: a new branch ``codex/<name>`` from ``main`` in ``.worktrees/<name>``,
  with a marker file, an optional port, and the project's setup commands.
- ``list``: the managed worktrees with branch, port, and pending work.
- ``merge <name>``: merge the branch into ``main`` and remove the worktree. Merges
  are serialized by a lock. The merge commit is made in a private landing checkout,
  where the commit hook checks it; ``main`` only fast-forwards to a checked commit,
  so a failed or killed merge leaves ``main`` as it was.
- ``delete <name>``: remove an abandoned worktree and its branch.

The script works from any checkout: it finds the primary checkout through Git's
common directory. Configure it for the project below.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import socket
import subprocess
import sys
import time
import uuid
from collections.abc import Iterator, Sequence
from contextlib import contextmanager, suppress
from datetime import datetime, timezone
from pathlib import Path

import _worktree_cleanup as cleanup

# --- Project configuration -------------------------------------------------------

PRIMARY_BRANCH = "main"
BRANCH_PREFIX = "codex/"
WORKTREES_DIR_NAME = ".worktrees"
MARKER_FILE_NAME = ".vorch-worktree"
"""JSON in each worktree's root (git-ignored): name, branch, port. Dev tooling reads it
to pick the worktree's port or data directory."""

SETUP_COMMANDS: list[list[str]] = [[sys.executable, "scripts/check.py", "tools"]]
"""Commands run in a new worktree, in order; failed setup removes disposable state.
They get VORCH_WORKTREE_NAME, VORCH_WORKTREE_PATH, VORCH_WORKTREE_PORT and
VORCH_PRIMARY_ROOT in their environment. Install each worktree's own dependencies
(for example ``["npm", "ci", "--prefix", "webui"]``); never link folders of another
checkout into a worktree, and never reinstall an editable package into an
environment that other checkouts share."""

PORT_BASE: int | None = None
"""When set, each worktree gets its own block of ports starting above this one."""
PORTS_PER_WORKTREE = 10

MERGE_WAIT_TIMEOUT_SECONDS = 30 * 60
LANDING_ATTEMPTS = 3
"""How often a merge is remade when main moved while its commit was checked."""

# ---------------------------------------------------------------------------------

NAME_PATTERN = re.compile(r"^[a-z0-9][a-z0-9-]{0,62}$")
CONFLICT_EXIT_CODE = 2


class WorktreeError(Exception):
    """A failure the command reports and exits on."""


def git(*args: str, cwd: Path | None = None) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        ["git", *args],
        cwd=cwd,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        check=False,
    )


def git_out(*args: str, cwd: Path | None = None) -> str:
    result = git(*args, cwd=cwd)
    if result.returncode != 0:
        raise WorktreeError(result.stderr.strip() or f"git {' '.join(args)} failed")
    return result.stdout.strip()


def primary_root() -> Path:
    """Return the primary checkout, whichever checkout runs this script."""
    here = Path(__file__).resolve().parent
    common = Path(git_out("rev-parse", "--path-format=absolute", "--git-common-dir", cwd=here))
    return common.parent


def show(**fields: object) -> None:
    for key, value in fields.items():
        print(f"{key}: {value}")


def posix(path: Path) -> str:
    return path.resolve().as_posix()


def ensure_no_directory_links(path: Path) -> None:
    """Keep the shared removal boundary available to other development tools."""
    cleanup.check_directory(path)


def ignored_files(path: Path) -> list[str]:
    return [entry for entry in git_out("ls-files", "--others", "--ignored", "--exclude-standard",
                                       "-z", cwd=path).split("\0")
            if entry and entry != MARKER_FILE_NAME]


def disposable_file(name: str) -> bool:
    """Only documented checkout-local scratch and generated output are disposable."""
    return (name.startswith((".tmp/", "gen/")) or "__pycache__" in Path(name).parts)


def remove_private_checkout(root: Path, path: Path) -> bool:
    """Remove a recorded private checkout, including its generated output."""
    trees = Worktrees(root)
    if path.parent != trees.dir or not path.name.startswith((".landing-", ".check-")):
        raise WorktreeError(f"unsafe private checkout path: {path}")
    record = trees.record(path)
    if record.get("kind") != "private":
        raise WorktreeError(f"private checkout has no ownership record: {path}")
    ensure_no_directory_links(path)
    registration = trees.registrations().get(path.resolve())
    if registration is not None and registration != "":
        raise WorktreeError(f"private checkout is now on a branch; kept: {path}")
    trees.remove_checkout(path, force=True)
    trees.forget(path)
    return True


def cleanup_task(trees: Worktrees, path: Path, branch: str) -> int:
    try:
        trees.remove(path, branch, force=False)
    except (WorktreeError, OSError) as exc:
        show(cleanup="pending")
        print(f"error: merge is saved, but cleanup is incomplete: {exc}")
        print(f"hint: retry from {posix(trees.root)}: python scripts/worktree.py delete {path.name}")
        return 1
    show(cleanup="complete")
    return 0


# --- Locks -------------------------------------------------------------------------


def _try_lock(handle) -> bool:
    handle.seek(0, os.SEEK_END)
    if handle.tell() == 0:
        handle.write(b"0")
        handle.flush()
    handle.seek(0)
    try:
        if sys.platform == "win32":
            import msvcrt

            msvcrt.locking(handle.fileno(), msvcrt.LK_NBLCK, 1)
        else:
            import fcntl

            fcntl.flock(handle.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError:
        return False
    return True


def _unlock(handle) -> None:
    handle.seek(0)
    with suppress(OSError):
        if sys.platform == "win32":
            import msvcrt

            msvcrt.locking(handle.fileno(), msvcrt.LK_UNLCK, 1)
        else:
            import fcntl

            fcntl.flock(handle.fileno(), fcntl.LOCK_UN)


@contextmanager
def file_lock(path: Path, timeout: float, waiting: str) -> Iterator[None]:
    """Hold an exclusive advisory lock on *path*; the OS releases it if the process dies."""
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("a+b") as handle:
        deadline = time.monotonic() + timeout
        announced = False
        while not _try_lock(handle):
            if time.monotonic() >= deadline:
                raise WorktreeError(f"{path.name} stayed busy for {int(timeout)} s; try again")
            if not announced:
                print(waiting, flush=True)
                announced = True
            time.sleep(0.5)
        try:
            yield
        finally:
            _unlock(handle)


# --- Worktree records --------------------------------------------------------------


class Worktrees:
    def __init__(self, root: Path) -> None:
        self.root = root.resolve()
        self.dir = self.root / WORKTREES_DIR_NAME

    def path(self, name: str) -> Path:
        if not NAME_PATTERN.match(name):
            raise WorktreeError("a task name is lowercase letters, digits and hyphens")
        if re.fullmatch(r"(?:con|prn|aux|nul|com[0-9]|lpt[0-9])", name):
            raise WorktreeError("a task name cannot be a Windows device name")
        path = self.dir / name
        if self.dir.is_symlink() or self.dir.is_junction() or path.is_symlink() or path.is_junction():
            raise WorktreeError("managed worktree paths cannot be directory links")
        if not path.resolve().is_relative_to(self.dir.resolve()):
            raise WorktreeError("worktree path escapes the managed directory")
        return path

    def marker(self, path: Path) -> dict[str, object]:
        try:
            data = json.loads((path / MARKER_FILE_NAME).read_text(encoding="utf-8"))
        except (OSError, ValueError):
            return {}
        return data if isinstance(data, dict) else {}

    def managed(self) -> list[Path]:
        if not self.dir.is_dir():
            return []
        return sorted(
            path
            for path in self.dir.iterdir()
            if path.is_dir()
            and not path.name.startswith(".")
            and (path / MARKER_FILE_NAME).is_file()
        )

    def state_path(self, path: Path) -> Path:
        state = self.dir / ".state"
        if (path.parent != self.dir or self.dir.is_symlink() or self.dir.is_junction()
                or state.is_symlink() or state.is_junction()):
            raise WorktreeError("unsafe worktree ownership directory")
        result = state / (path.name + ".json")
        if result.is_symlink() or result.is_junction():
            raise WorktreeError("worktree ownership record cannot be a link")
        return result

    def record(self, path: Path) -> dict:
        record_path = self.state_path(path)
        if not record_path.exists():
            return {}
        try:
            record = json.loads(record_path.read_text(encoding="utf-8"))
            if (not isinstance(record, dict) or record.get("version") != 1
                    or record.get("repository") != posix(self.root)
                    or record.get("path") != posix(path)
                    or record.get("name") != path.name
                    or record.get("kind") not in {"task", "private"}
                    or record.get("phase") not in {"ready", "cleanup"}
                    or not isinstance(record.get("branch"), str)
                    or not isinstance(record.get("owner"), str)
                    or not re.fullmatch(r"[0-9a-f]{32}", record["owner"])):
                raise ValueError("ownership fields do not match")
        except (ValueError, TypeError) as exc:
            raise WorktreeError(f"invalid ownership record for {path.name}: {exc}") from exc
        return record

    def save(self, path: Path, record: dict) -> None:
        destination = self.state_path(path)
        destination.parent.mkdir(parents=True, exist_ok=True)
        temporary = destination.with_suffix("." + uuid.uuid4().hex + ".tmp")
        try:
            with temporary.open("x", encoding="utf-8") as handle:
                handle.write(json.dumps(record, indent=2) + "\n")
            temporary.replace(destination)
        finally:
            temporary.unlink(missing_ok=True)

    def register(self, path: Path, branch: str, *, kind: str = "task") -> dict:
        record = {"version": 1, "repository": posix(self.root), "path": posix(path),
                  "name": path.name, "branch": branch, "kind": kind,
                  "owner": uuid.uuid4().hex, "phase": "ready"}
        if kind == "task":
            marker = {**self.marker(path), "name": path.name, "branch": branch,
                      "owner": record["owner"]}
            (path / MARKER_FILE_NAME).write_text(json.dumps(marker, indent=2) + "\n", encoding="utf-8")
        self.save(path, record)
        return record

    def forget(self, path: Path) -> None:
        self.state_path(path).unlink(missing_ok=True)

    def registrations(self) -> dict[Path, str]:
        """Read Git's exact checkout identities without falling through a missing .git."""
        entries = git_out("worktree", "list", "--porcelain", "-z", cwd=self.root).split("\0")
        result = {}
        path = None
        for entry in entries:
            if entry.startswith("worktree "):
                path = Path(entry[9:]).resolve()
                result[path] = ""
            elif entry.startswith("branch ") and path is not None:
                result[path] = entry[7:].removeprefix("refs/heads/")
        return result

    def require(self, name: str, *, recovering: bool = False) -> tuple[Path, str]:
        """Validate live ownership, or a recorded cleanup whose checkout is already gone."""
        path = self.path(name)
        expected = BRANCH_PREFIX + name
        marker = self.marker(path)
        record = self.record(path)
        if record and (record["kind"] != "task" or record.get("branch") != expected):
            raise WorktreeError("worktree ownership does not match its task branch")
        if marker:
            if (marker.get("name") != name or marker.get("branch") != expected
                    or (record and marker.get("owner") != record["owner"])):
                raise WorktreeError("worktree marker does not match its recorded ownership")
            if marker.get("data_dir") != (path / ".tmp" / "dev-instance").as_posix():
                raise WorktreeError("worktree test data must stay inside its own .tmp/dev-instance")
        elif not (recovering and record.get("phase") == "cleanup"):
            raise WorktreeError(f"no managed worktree '{name}' in {posix(self.dir)}")

        registered = self.registrations().get(path.resolve())
        if registered is not None and registered != expected:
            raise WorktreeError("registered checkout does not match its managed branch")
        if (path / ".git").is_file():
            if registered is None:
                raise WorktreeError("checkout is not registered with this repository")
            common = git_out("rev-parse", "--path-format=absolute", "--git-common-dir", cwd=path)
            primary_common = git_out("rev-parse", "--path-format=absolute", "--git-common-dir", cwd=self.root)
            if (Path(common).resolve() != Path(primary_common).resolve()
                    or Path(git_out("rev-parse", "--show-toplevel", cwd=path)).resolve() != path.resolve()):
                raise WorktreeError("worktree belongs to a different repository")
        elif not recovering or not (record or marker):
            raise WorktreeError("worktree Git metadata is missing; restore it before merging")
        if not record:
            self.register(path, expected)  # Validate legacy checkouts before recording ownership.
        return path, expected

    def pending(self, path: Path, branch: str) -> tuple[list[str], int]:
        """Return the worktree's uncommitted entries and its commits that main lacks."""
        status = [
            line
            for line in git_out("status", "--porcelain", cwd=path).splitlines()
            if line and line != "?? " + MARKER_FILE_NAME
        ]
        ahead = self.ahead(branch)
        return status, ahead

    def ahead(self, branch: str) -> int:
        if git("show-ref", "--verify", "--quiet", "refs/heads/" + branch, cwd=self.root).returncode == 1:
            return 0
        return int(git_out("rev-list", "--count", f"{PRIMARY_BRANCH}..{branch}", cwd=self.root))

    def remove_checkout(self, path: Path, *, force: bool) -> None:
        """Finish filesystem removal only after Git deregisters, or explicit discard."""
        ensure_no_directory_links(path)
        if path.exists():
            cleanup.stop_checkout_processes(path)
        if path.resolve() in self.registrations():
            result = git("worktree", "remove", *(["--force"] if force else []), str(path), cwd=self.root)
            if result.returncode and not force and path.resolve() in self.registrations():
                raise WorktreeError(result.stderr.strip() or "Git refused worktree removal")
        if path.exists():
            cleanup.remove_directory(path)
        if path.resolve() in self.registrations():
            git_out("worktree", "remove", "--force", str(path), cwd=self.root)

    def free_port(self) -> int | None:
        if PORT_BASE is None:
            return None
        used = {self.marker(path).get("port") for path in self.managed()}
        for index in range(1, 500):
            port = PORT_BASE + index * PORTS_PER_WORKTREE
            if port in used:
                continue
            with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as probe:
                if probe.connect_ex(("127.0.0.1", port)) != 0:
                    return port
        raise WorktreeError("no free port block found")

    def remove(self, path: Path, branch: str, *, force: bool) -> None:
        """Remove disposable test data, checkout and branch; retain recovery state on failure."""
        with file_lock(self.private_lock(path), 60, "waiting for task cleanup..."):
            self._remove(path, branch, force=force)

    def _remove(self, path: Path, branch: str, *, force: bool) -> None:
        checked, checked_branch = self.require(path.name, recovering=True)
        if checked.resolve() != path.resolve() or checked_branch != branch:
            raise WorktreeError("worktree changed before cleanup; nothing removed")
        ensure_no_directory_links(path)
        if not force:
            if (path / ".git").is_file():
                status, ahead = self.pending(path, branch)
                retained = [name for name in ignored_files(path) if not disposable_file(name)]
            else:
                status, ahead = [], self.ahead(branch)
                retained = [item.relative_to(path).as_posix() for item in path.rglob("*")
                            if not item.is_dir() and item.name != MARKER_FILE_NAME
                            and not disposable_file(item.relative_to(path).as_posix())]
            if status or ahead or retained:
                for name in [*status, *retained]:
                    print(f"retained: {name}")
                raise WorktreeError(
                    "worktree kept: uncommitted, unmerged or non-disposable files remain; "
                    "review before using --force"
                )
        if Path.cwd().resolve().is_relative_to(path.resolve()):
            os.chdir(self.root)
        record = self.record(path)
        record["phase"] = "cleanup"
        self.save(path, record)  # Survives Git removing both the marker and its registration.
        marker_path = path / MARKER_FILE_NAME
        marker = marker_path.read_bytes() if marker_path.exists() else None
        marker_path.unlink(missing_ok=True)
        deferred = None
        try:
            self.remove_checkout(path, force=force)
        except (OSError, WorktreeError):
            if (path.exists() and next(path.iterdir(), None) is None
                    and path.resolve() not in self.registrations()):
                deferred = cleanup.directory_identity(path)
                record["empty_directory"] = list(deferred)
                self.save(path, record)
            else:
                if marker is not None and path.is_dir():
                    marker_path.write_bytes(marker)
                raise
        if git("show-ref", "--verify", "--quiet", "refs/heads/" + branch, cwd=self.root).returncode == 0:
            git_out("branch", "-D" if force else "-d", branch, cwd=self.root)
        if deferred is not None:
            cleanup.defer_empty(self.root, path.name, record["owner"], deferred)
            raise WorktreeError("only the empty directory is still held by a process; "
                                "background cleanup waits for release (or retry delete)")
        self.forget(path)

    def sweep(self, *, skip: str | None = None) -> None:
        """Recover recorded abandoned private checkouts; never infer ownership from a name."""
        state_dir = self.state_path(self.dir / "probe").parent
        if not state_dir.exists():
            return
        for source in sorted(state_dir.glob("*.json")):
            path = self.dir / source.stem
            record = self.record(path)
            if not record or path.name == skip:
                continue
            if record["kind"] == "private":
                lock = self.private_lock(path)
                with lock.open("a+b") as handle:
                    if not _try_lock(handle):
                        continue
                    try:
                        if self.record(path):
                            remove_private_checkout(self.root, path)
                    finally:
                        _unlock(handle)
            elif record["phase"] == "cleanup" and not path.exists():
                self.remove(path, record["branch"], force=False)

    def private_lock(self, path: Path) -> Path:
        lock = self.state_path(path).with_suffix(".lock")
        lock.parent.mkdir(parents=True, exist_ok=True)
        if lock.is_symlink() or lock.is_junction():
            raise WorktreeError("private checkout lock cannot be a link")
        return lock

    @contextmanager
    def private_checkout(self, prefix: str, label: str, ref: str) -> Iterator[Path]:
        if prefix not in {".landing-", ".check-"} or not NAME_PATTERN.fullmatch(label):
            raise WorktreeError("invalid private checkout name")
        path = self.dir / (prefix + label + "-" + uuid.uuid4().hex[:12])
        lock = self.private_lock(path)
        try:
            with file_lock(lock, 0, "private checkout busy"):
                self.register(path, "", kind="private")
                try:
                    git_out("worktree", "add", "--detach", str(path), ref, cwd=self.root)
                    yield path
                finally:
                    remove_private_checkout(self.root, path)
        finally:
            with suppress(OSError):
                lock.unlink(missing_ok=True)


# --- Commands ----------------------------------------------------------------------


def create(trees: Worktrees, args: argparse.Namespace) -> int:
    name: str = args.name
    branch = BRANCH_PREFIX + name
    path = trees.path(name)
    trees.sweep()
    if path.exists():
        raise WorktreeError(f"worktree '{name}' already exists: {posix(path)}")
    if (
        git("rev-parse", "--verify", "--quiet", f"refs/heads/{branch}", cwd=trees.root).returncode
        == 0
    ):
        raise WorktreeError(f"branch '{name}' already exists; choose another task name")

    with file_lock(trees.dir / ".create.lock", 60, "waiting for another create..."):
        if path.exists() or trees.record(path):
            raise WorktreeError(f"worktree '{name}' still exists or has pending cleanup; retry delete")
        git_out("worktree", "add", "-b", branch, str(path), PRIMARY_BRANCH, cwd=trees.root)
        port = trees.free_port()
        marker = {
            "name": name,
            "branch": branch,
            "port": port,
            "data_dir": (path / ".tmp" / "dev-instance").as_posix(),
            "target_dir": (trees.root / "target").as_posix(),
            "created": datetime.now(timezone.utc).isoformat(timespec="seconds"),
        }
        (path / MARKER_FILE_NAME).write_text(json.dumps(marker, indent=2) + "\n", encoding="utf-8")
        trees.register(path, branch)
        (path / ".tmp" / "dev-instance").mkdir(parents=True, exist_ok=True)

    env = {
        **os.environ,
        "VORCH_WORKTREE_NAME": name,
        "VORCH_WORKTREE_PATH": str(path),
        "VORCH_WORKTREE_PORT": "" if port is None else str(port),
        "VORCH_PRIMARY_ROOT": str(trees.root),
        "VWATCH_HOME": marker["data_dir"],
    }
    try:
        for command in SETUP_COMMANDS:
            print(f"setup: {' '.join(command)}", flush=True)
            executable = shutil.which(command[0]) or command[0]
            result = subprocess.run([executable, *command[1:]], cwd=path, env=env, check=False)
            if result.returncode != 0:
                raise WorktreeError(f"setup command failed: {command}")
    except (OSError, WorktreeError) as exc:
        try:
            trees.remove(path, branch, force=False)
        except (OSError, WorktreeError) as removal:
            raise WorktreeError(f"{exc}; setup cleanup is incomplete: {removal}") from exc
        raise WorktreeError(f"{exc}; disposable checkout and branch removed") from exc

    show(name=name, branch=branch, path=posix(path), data_dir=marker["data_dir"],
         target_dir=marker["target_dir"], **({"port": port} if port is not None else {}))
    return 0


def list_worktrees(trees: Worktrees, _args: argparse.Namespace) -> int:
    registered = trees.registrations()
    paths = set(registered) - {trees.root}
    paths.update(trees.managed())
    state_dir = trees.state_path(trees.dir / "probe").parent
    if state_dir.exists():
        for source in state_dir.glob("*.json"):
            path = trees.dir / source.stem
            if trees.record(path).get("kind") == "task":
                paths.add(path)
    paths = sorted(path for path in paths if path.parent != trees.dir
                   or trees.record(path).get("kind") != "private")
    if not paths:
        show(status="empty")
        return 0
    for index, path in enumerate(paths):
        if index:
            print()
        branch = registered.get(path, "") or "?"
        owned = path.parent == trees.dir and bool(trees.record(path) or trees.marker(path))
        if branch == "?" and owned:
            branch = trees.record(path).get("branch", "?")
        status, ahead = trees.pending(path, branch) if branch != "?" and (path / ".git").is_file() else ([], 0)
        port = trees.marker(path).get("port")
        show(
            name=path.name,
            branch=branch,
            path=posix(path),
            managed=owned,
            cleanup=trees.record(path).get("phase", "ready") if owned else "app-or-external",
            **({"port": port} if port is not None else {}),
            uncommitted=len(status),
            commits=ahead,
        )
    return 0


def _merge_conflicts(root: Path, branch: str) -> list[str]:
    """Return the paths merging *branch* into main conflicts on, without touching main."""
    result = git(
        "merge-tree",
        "--write-tree",
        "--name-only",
        "--no-messages",
        PRIMARY_BRANCH,
        branch,
        cwd=root,
    )
    if result.returncode not in (0, 1):
        raise WorktreeError("merge preflight failed: " + result.stderr.strip())
    if result.returncode == 0:
        return []
    return [line for line in result.stdout.splitlines()[1:] if line.strip()]


def _fast_forward(root: Path, commit: str) -> subprocess.CompletedProcess[str]:
    for attempt in range(6):
        if git_out("branch", "--show-current", cwd=root) != PRIMARY_BRANCH:
            return subprocess.CompletedProcess(
                ["git", "merge"], 1, "", "primary checkout left main during the checks; nothing landed"
            )
        result = git("merge", "--no-autostash", "--ff-only", "-q", commit, cwd=root)
        if result.returncode == 0 or "index.lock" not in result.stderr or attempt == 5:
            return result
        time.sleep(1)
    return result


@contextmanager
def _landing_checkout(trees: Worktrees, name: str) -> Iterator[Path]:
    with trees.private_checkout(".landing-", name, PRIMARY_BRANCH) as landing:
        yield landing


def _land(trees: Worktrees, name: str, branch: str, message: str) -> str:
    """Make, check and land the merge commit; return the commit main now points to."""
    root = trees.root
    with _landing_checkout(trees, name) as landing:
        for _attempt in range(LANDING_ATTEMPTS):
            base = git_out("rev-parse", PRIMARY_BRANCH, cwd=root)
            git_out("reset", "-q", "--hard", base, cwd=landing)
            merged = git("merge", "--no-autostash", "--no-ff", "--no-commit", branch, cwd=landing)
            if merged.returncode != 0:
                conflicts = git_out("diff", "--name-only", "--diff-filter=U", cwd=landing)
                git("merge", "--abort", cwd=landing)
                for path in conflicts.splitlines():
                    print(f"conflicted: {path}")
                raise WorktreeError(
                    f"merging '{branch}' into {PRIMARY_BRANCH} failed; main is unchanged: "
                    f"{merged.stderr.strip()}\nhint: in the worktree run `git rebase "
                    f"{PRIMARY_BRANCH}`, resolve, commit, and merge again"
                )
            if git("rev-parse", "-q", "--verify", "MERGE_HEAD", cwd=landing).returncode != 0:
                return base  # main already contains the branch

            print("checking the merge commit (no output until done)...", flush=True)
            if not all((landing / ".githooks" / hook).is_file()
                       for hook in ("pre-commit", "commit-msg")):
                raise WorktreeError("landing checkout is missing the tracked commit hooks; main unchanged")
            committed = git("commit", "-m", message, cwd=landing)
            commit = git_out("rev-parse", "HEAD", cwd=landing)
            output = (committed.stdout + committed.stderr).strip()
            if output:
                print(output)
            if committed.returncode != 0 or commit == base:
                raise WorktreeError(
                    "the merge commit failed the commit check; main is unchanged\n"
                    f"hint: in the worktree run `git rebase {PRIMARY_BRANCH}`, fix the problems "
                    "above, commit, and merge again"
                )

            landed = _fast_forward(root, commit)
            if landed.returncode == 0:
                return commit
            if git_out("rev-parse", PRIMARY_BRANCH, cwd=root) == base:
                raise WorktreeError(
                    f"main could not be fast-forwarded: {landed.stderr.strip()}\n"
                    "hint: uncommitted changes in the primary checkout overlap the merge; "
                    "they must be committed or set aside before the merge can land"
                )
            print("main moved while the merge commit was checked; merging again...", flush=True)
    raise WorktreeError(
        f"main moved during each of {LANDING_ATTEMPTS} checks; main is unchanged by this merge; "
        "run the merge again"
    )


def merge(trees: Worktrees, args: argparse.Namespace) -> int:
    name: str = args.name
    trees.sweep(skip=name)
    path, branch = trees.require(name, recovering=True)
    current = git_out("branch", "--show-current", cwd=trees.root)
    if current != PRIMARY_BRANCH:
        raise WorktreeError(
            f"the primary checkout is on '{current}', not '{PRIMARY_BRANCH}'; switch it back first"
        )
    status, ahead = (trees.pending(path, branch) if (path / ".git").is_file()
                     else ([], trees.ahead(branch)))
    if status:
        for line in status:
            print(f"uncommitted: {line}")
        raise WorktreeError(
            "the worktree has uncommitted or untracked files; commit or remove them"
        )

    if ahead == 0:
        print(f"'{branch}' has no commits that {PRIMARY_BRANCH} lacks; removing the worktree")
        show(name=name, status="already-merged")
        return cleanup_task(trees, path, branch)
    if not (path / ".git").is_file():
        raise WorktreeError("worktree Git metadata is missing; restore it before merging")

    conflicts = _merge_conflicts(trees.root, branch)
    if conflicts:
        for conflict in conflicts:
            print(f"conflicted: {conflict}")
        print(
            f"hint: in the worktree run `git rebase {PRIMARY_BRANCH}`, resolve, commit, "
            "and merge again"
        )
        print(f"error: merging '{branch}' into {PRIMARY_BRANCH} conflicts; main is unchanged")
        return CONFLICT_EXIT_CODE

    message = args.message or f"chore(merge): {name}"
    with file_lock(
        trees.dir / ".merge.lock", args.wait_timeout, "waiting for another session's merge..."
    ):
        if git_out("branch", "--show-current", cwd=trees.root) != PRIMARY_BRANCH:
            raise WorktreeError("primary checkout left main while waiting; nothing merged")
        status, _ahead = trees.pending(path, branch)
        if status:
            raise WorktreeError("task worktree changed while waiting; nothing merged")
        if git_out("config", "--get", "core.hooksPath", cwd=trees.root) != ".githooks":
            raise WorktreeError("enable the tracked hooks: git config core.hooksPath .githooks")
        try:
            commit = _land(trees, name, branch, message)
        except (OSError, WorktreeError):
            if trees.ahead(branch) == 0:
                show(name=name, status="merged", cleanup="pending")
            raise

    show(name=name, status="merged", commit=commit[:12], branch=branch)
    return cleanup_task(trees, path, branch)


def delete(trees: Worktrees, args: argparse.Namespace) -> int:
    name: str = args.name
    trees.sweep(skip=name)
    path, branch = trees.require(name, recovering=True)
    trees.remove(path, branch, force=args.force)
    show(name=name, status="deleted")
    return 0


def remove_released(trees: Worktrees, args: argparse.Namespace) -> int:
    path = trees.path(args.name)
    record = trees.record(path)
    identity = (args.device, args.inode)
    if (record.get("owner") != args.owner or record.get("phase") != "cleanup"
            or record.get("empty_directory") != list(identity)):
        return 1
    if not cleanup.release_empty(path, identity):
        return 1
    if (trees.record(path).get("owner") != args.owner or trees.ahead(record["branch"])
            or path.resolve() in trees.registrations()):
        return 1
    # A failed branch deletion is still a foreground recovery, never a background discard.
    if git("show-ref", "--verify", "--quiet", "refs/heads/" + record["branch"], cwd=trees.root).returncode == 0:
        return 1
    trees.forget(path)
    return 0


def parse_args(argv: Sequence[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("create", help="create a task worktree").add_argument("name")
    commands.add_parser("list", help="list task worktrees")
    merging = commands.add_parser("merge", help="merge a task into main and remove it")
    merging.add_argument("name")
    merging.add_argument("-m", "--message", help="merge commit message (default: chore(merge): <name>)")
    merging.add_argument(
        "--wait-timeout",
        type=float,
        default=MERGE_WAIT_TIMEOUT_SECONDS,
        help="seconds to wait for another merge",
    )
    deleting = commands.add_parser("delete", help="remove a task worktree and its branch")
    deleting.add_argument("name")
    deleting.add_argument(
        "--force", action="store_true", help="discard uncommitted or unmerged work"
    )
    released = commands.add_parser("remove-released", help="finish empty-directory cleanup (internal)")
    released.add_argument("name")
    released.add_argument("--owner", required=True)
    released.add_argument("--device", required=True, type=int)
    released.add_argument("--inode", required=True, type=int)
    return parser.parse_args(argv)


def main(argv: Sequence[str] | None = None) -> int:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(errors="replace")
    args = parse_args(sys.argv[1:] if argv is None else argv)
    commands = {"create": create, "list": list_worktrees, "merge": merge, "delete": delete,
                "remove-released": remove_released}
    try:
        return commands[args.command](Worktrees(primary_root()), args)
    except (WorktreeError, OSError) as exc:
        print(f"error: {exc}")
        return 1


if __name__ == "__main__":
    sys.exit(main())
