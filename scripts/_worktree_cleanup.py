"""Filesystem cleanup for owned checkouts; lifecycle decisions stay in worktree.py."""

from __future__ import annotations

import os
import shutil
import stat
import subprocess
import sys
import time
from pathlib import Path


def check_directory(path: Path) -> None:
    """Refuse links, embedded repositories and unreadable directory contents."""
    try:
        path.lstat()
    except FileNotFoundError:
        return  # A previous cleanup may already have removed this directory.
    if path.is_symlink() or path.is_junction():
        raise OSError(f"directory link prevents safe removal: {path}")

    def unreadable(error: OSError) -> None:
        raise error

    for current, dirs, files in os.walk(path, followlinks=False, onerror=unreadable):
        for name in dirs:
            item = Path(current) / name
            if item.is_symlink() or item.is_junction():
                raise OSError(f"directory link prevents safe removal: {item}")
        if ".git" in dirs or (".git" in files and Path(current) != path):
            raise OSError(f"embedded repository prevents safe removal: {current}")


def _writable_retry(function, path, _error) -> None:
    """Clear read-only on this entry, without following links, then retry."""
    mode = os.lstat(path).st_mode | stat.S_IWRITE
    if os.chmod in os.supports_follow_symlinks:
        os.chmod(path, mode, follow_symlinks=False)
    elif not os.path.islink(path):
        os.chmod(path, mode)
    function(path)


def remove_directory(path: Path) -> None:
    """Retry transient Windows locks; keep the final failure visible to the owner."""
    for attempt in range(3):
        check_directory(path)
        try:
            shutil.rmtree(path, onexc=_writable_retry)
            return
        except FileNotFoundError:
            if not path.exists():
                return
            raise
        except OSError:
            if not path.exists():
                return
            if attempt == 2:
                raise
            time.sleep(0.2)


def stop_checkout_processes(path: Path) -> None:
    """Stop only executable images inside the verified disposable checkout.

    The shared Cargo target and the installed application are outside this path.
    Pass the literal path in the environment, never interpolate it into PowerShell.
    """
    if os.name != "nt":
        return
    script = r"""
$ErrorActionPreference = 'Stop'
$prefix = [IO.Path]::GetFullPath($env:VORCH_CLEANUP_PATH).TrimEnd('\') + '\'
Get-Process | Where-Object {
    $_.Path -and $_.Path.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)
} | ForEach-Object {
    Write-Output ('stopping: ' + $_.Path)
    try { if (-not $_.HasExited) { Stop-Process -InputObject $_ -Force } }
    catch { if (-not $_.HasExited) { throw } }
    if (-not $_.WaitForExit(5000)) { throw 'checkout process did not exit' }
}
"""
    result = subprocess.run(
        ["powershell", "-NoProfile", "-NonInteractive", "-Command", script],
        env={**os.environ, "VORCH_CLEANUP_PATH": str(path)},
        capture_output=True, text=True, encoding="utf-8", errors="replace", check=False,
        creationflags=subprocess.CREATE_NO_WINDOW,
    )
    if result.stdout.strip():
        print(result.stdout.strip())
    if result.returncode:
        raise OSError("checkout processes could not be stopped: " + result.stderr.strip())


def directory_identity(path: Path) -> tuple[int, int]:
    info = path.stat(follow_symlinks=False)
    return info.st_dev, info.st_ino


def release_empty(path: Path, identity: tuple[int, int], timeout: float = 300,
                  *, wait=time.sleep) -> bool:
    """Remove only the same empty directory, once its shell releases it."""
    deadline = time.monotonic() + timeout
    while True:
        try:
            if path.is_symlink() or path.is_junction() or directory_identity(path) != identity:
                return False
            if next(path.iterdir(), None) is not None:
                return False
            path.rmdir()  # Any newly created file also makes this refuse.
            return True
        except FileNotFoundError:
            return True
        except OSError:
            if time.monotonic() >= deadline:
                return False
            wait(0.5)


def defer_empty(root: Path, name: str, owner: str, identity: tuple[int, int]) -> None:
    """Run the primary script after the deleting command and its shell release CWD."""
    options = {"cwd": root, "stdin": subprocess.DEVNULL, "stdout": subprocess.DEVNULL,
               "stderr": subprocess.DEVNULL, "close_fds": True}
    if os.name == "nt":
        options["creationflags"] = (subprocess.DETACHED_PROCESS | subprocess.CREATE_NO_WINDOW
                                    | subprocess.CREATE_NEW_PROCESS_GROUP)
    else:
        options["start_new_session"] = True
    subprocess.Popen(
        [sys.executable, str(root / "scripts" / "worktree.py"), "remove-released", name,
         "--owner", owner, "--device", str(identity[0]), "--inode", str(identity[1])],
        **options,
    )
