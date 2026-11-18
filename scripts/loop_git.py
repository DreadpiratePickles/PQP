"""Git side of the loop runner: the one git helper, the worker's clone, the
scratch oracle tree and the protected-path checks (used by scripts/loop_runner.py).

Every git command of the runner is built in `GitOps.run_git`: it adds
`-c core.hooksPath=/dev/null -c core.fsmonitor=false -c diff.external=` and the
environment `GIT_CONFIG_NOSYSTEM=1 GIT_LITERAL_PATHSPECS=1 GIT_TERMINAL_PROMPT=0
GIT_ALLOW_PROTOCOL=file`, and always starts the process in the controlling
checkout's directory.

Isolation of the worker's clone: the clone is created from the controlling
repository by the runner, immediately before the worker starts, and is deleted
as soon as the worker's branch has been fetched. The runner never runs git
with `-C` (or a working directory) inside a clone after the worker has had it,
because the clone's `.git/config` and `.git/info/attributes` are the worker's
(filter drivers, `url.*.insteadOf` with the ext protocol, `core.worktree`
would execute commands or redirect the runner). The only contact with the
worker's repository afterwards is `git fetch <clone> refs/heads/<branch>`
started from the controlling repository, whose configuration is the runner's.
(That fetch starts `git upload-pack` in the clone; the runner's `-c` options
and environment pass to it, and it runs no hook.) Everything after that (diff,
protected-path check, scratch tree, keep) uses only objects of the controlling
repository.

Limits: worker, oracle and runner are the same operating-system user. A worker
that writes into the controlling checkout by absolute path, or poisons a build
cache that the oracle later reuses, is not prevented; the oracle runs worker
code and so can write anywhere that user can.
"""
from __future__ import annotations

import contextlib
import hashlib
import os
import pathlib
import re
import shutil
import stat
import tempfile
from typing import Any, Callable, Iterator

import loop_state as ls
from loop_state import CmdResult, GitFailure, Stop, first_line

GIT_FLAGS = ["-c", "core.hooksPath=/dev/null", "-c", "core.fsmonitor=false",
             "-c", "diff.external=", "-c", "protocol.file.allow=always"]
GIT_ENV = {"GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_SYSTEM": "/dev/null", "GIT_CONFIG_GLOBAL": "/dev/null",
           "GIT_LITERAL_PATHSPECS": "1", "GIT_TERMINAL_PROMPT": "0", "GIT_ALLOW_PROTOCOL": "file",
           "GIT_OPTIONAL_LOCKS": "0"}
# Only the read of user.name / user.email sees the user's global file (to hand an identity to the
# worker's clone); `git config --get` runs no configured command.
GIT_ENV_IDENTITY = {key: value for key, value in GIT_ENV.items() if key != "GIT_CONFIG_GLOBAL"}
SPECIAL_MODES = ("120000", "160000")  # symlink, submodule
_SKIP = r"(?:\s|/\*.*?\*/|//[^\n]*(?:\n|$))+"
EXTERN_STD_RE = re.compile(r"\bextern" + _SKIP + r"crate" + _SKIP + r"std\b", re.DOTALL)
INNER_ATTRIBUTE = "#!["
TEST_FORBIDDEN = ((re.compile(r"\bstd\s*::\s*process\b"), "std::process"),
                  (re.compile(r"\bprocess\s*::\s*(?:exit|abort)\b"), "process::exit or process::abort"),
                  (re.compile(r"\blibc\b"), "libc"))
CHUNK = 200
BLOCKED_LIMIT = 4096
ExecFn = Callable[..., CmdResult]  # (args, cwd, timeout_s=None, extra_env=None) -> CmdResult


def _within(inner: str, outer: str) -> bool:
    return inner == outer or inner.startswith(outer.rstrip(os.sep) + os.sep)


def _make_writable(func: Callable[[str], Any], path: str, _exc: Any) -> None:
    if func not in (os.unlink, os.remove, os.rmdir):  # a directory that could not be opened or listed
        return  # (the pre-pass of _rmtree made it writable; a failure then shows at the rmdir)
    for target in (os.path.dirname(path) or ".", path):
        with contextlib.suppress(OSError, NotImplementedError):
            os.chmod(target, 0o700, follow_symlinks=False)  # never through a link to an outside file
    func(path)


def _rmtree(path: str | pathlib.Path) -> None:
    """Delete a tree even when it holds directories the code under test made unreadable. Only
    real directories are changed (never through a link to something outside)."""
    pending = [str(path)]
    while pending:
        folder = pending.pop()
        with contextlib.suppress(OSError, NotImplementedError):
            os.chmod(folder, 0o700, follow_symlinks=False)
        try:
            with os.scandir(folder) as entries:
                pending += [entry.path for entry in entries if entry.is_dir(follow_symlinks=False)]
        except OSError:
            continue
    shutil.rmtree(path, onerror=_make_writable)
    if os.path.lexists(path):  # a removal that silently left the directory behind is an error
        raise OSError(f"{path} still exists after its removal")


class GitOps:
    def __init__(self, cfg: ls.Config, exec_fn: ExecFn) -> None:
        self.cfg = cfg
        self._exec = exec_fn
        self._protected_globs: list[str] | None = None
        self.warn: Callable[[str], None] = lambda text: None

    # The helper -----------------------------------------------------------

    def run_git(self, repo: pathlib.Path | None, *args: str) -> CmdResult:
        """The one place a git command line is built (hardened); the process always
        starts in the controlling checkout's directory. `repo` None means no -C."""
        prefix = ["-C", str(repo)] if repo is not None else []
        return self._exec(["git", *GIT_FLAGS, *prefix, *args], self.cfg.control_root, None, GIT_ENV)

    def git(self, repo: pathlib.Path | None, *args: str, fatal: bool = False) -> str:
        """Run git; a failure is a GitFailure (a failed iteration) or, with fatal, a Stop."""
        result = self.run_git(repo, *args)
        if result.returncode != 0:
            name = " ".join(args[:2]) if args[0] == "worktree" else args[0]
            line = first_line(result.output)
            if fatal:
                raise Stop(f"git: {name} failed: {line}")
            raise GitFailure(f"git: {name} failed: {line}", f"git {name}", line)
        return result.output.rstrip("\n")

    # The worker's clone ---------------------------------------------------

    def clone_path(self, unit_id: str, number: int) -> pathlib.Path:
        """`<loop_clone>-<unit>-<n>`: a path no earlier worker can know (unit id reduced to the
        characters a checklist id may have)."""
        return pathlib.Path(f"{self.cfg.loop_clone}-{re.sub(r'[^A-Za-z0-9._-]', '_', unit_id)}-{number}")

    def _allowed_clone(self, clone: pathlib.Path) -> bool:
        """The configured clone path, its `-baseline`, a per-iteration `-<unit>-<n>` or an
        unfinished `-tmp-<random>` sibling: nothing else may be deleted by the runner."""
        base, path = os.path.normpath(self.cfg.loop_clone), os.path.normpath(clone)
        if path in (base, base + "-baseline"):
            return True
        if os.path.dirname(path) != os.path.dirname(base):
            return False
        prefix = os.path.basename(base) + "-"
        name = os.path.basename(path)
        return name.startswith(prefix) and re.fullmatch(
            r"(?:[A-Za-z0-9._-]+-\d+|tmp-[A-Za-z0-9_]+)", name[len(prefix):]) is not None

    def remove_clone(self, clone: pathlib.Path) -> None:
        """Delete a clone directory, but only the configured clone or baseline clone path,
        never the controlling checkout, a directory inside it or one above it."""
        cfg = self.cfg
        if not self._allowed_clone(clone):
            raise Stop(f"git: refusing to delete {clone}: it is not the configured clone path")
        real, root = os.path.realpath(clone), os.path.realpath(cfg.control_root)
        if _within(real, root) or _within(root, real):
            raise Stop(f"git: refusing to delete {clone}: it is the controlling checkout, "
                       "inside it or above it")
        if os.path.islink(clone):
            raise Stop(f"git: refusing to delete {clone}: it is a symbolic link")
        if not os.path.lexists(clone):
            return
        try:
            _rmtree(clone)
        except OSError as error:
            raise Stop(f"git: cannot delete clone {clone}: {error}") from None

    @staticmethod
    def clone_problem(clone: pathlib.Path) -> str | None:
        """Why the clone path cannot be fetched from (missing, a symbolic link, not a
        directory), or None. A link is never followed: the worker owns what it points to."""
        if os.path.islink(clone):
            return "the clone is a symbolic link"
        if not os.path.lexists(clone):
            return "the clone is missing"
        if not os.path.isdir(clone):
            return "the clone is not a directory"
        return None

    def discard_unusable_clone(self, clone: pathlib.Path) -> None:
        """Remove a clone path that is a link or a plain file (never a directory, never
        followed), but only the configured clone or baseline clone path."""
        if not self._allowed_clone(clone):
            raise Stop(f"git: refusing to delete {clone}: it is not the configured clone path")
        if os.path.islink(clone) or (os.path.lexists(clone) and not os.path.isdir(clone)):
            try:
                os.unlink(clone)
            except OSError as error:
                raise Stop(f"git: cannot delete clone {clone}: {error}") from None

    def prepare_clone(self, clone: pathlib.Path, branch: str, sha: str) -> None:
        """A fresh clone at `sha` on a new branch. Runs before the worker starts, so
        the clone is still the runner's own. A failure is a GitFailure."""
        root = self.cfg.control_root
        if not self.cfg.hardened:  # the fixed clone path of the in-process callers
            self.remove_clone(clone)
            self._build_clone(clone, branch, sha)
            return
        real, real_root = os.path.realpath(clone), os.path.realpath(root)
        if _within(real, real_root) or _within(real_root, real):
            raise Stop(f"git: refusing to use {clone}: it is the controlling checkout, inside it or above it")
        if not self._allowed_clone(clone):
            raise Stop(f"git: refusing to use {clone}: it is not a clone path of this configuration")
        if os.path.lexists(clone):
            raise Stop(f"git: clone path exists: {clone}; the runner does not delete it, a human decides")
        try:
            os.makedirs(os.path.dirname(clone), exist_ok=True)
            temp = pathlib.Path(tempfile.mkdtemp(prefix=os.path.basename(self.cfg.loop_clone) + "-tmp-",
                                                 dir=os.path.dirname(clone)))
        except OSError as error:
            raise Stop(f"git: cannot create a clone directory next to {clone}: {error}") from None
        try:
            self._build_clone(temp, branch, sha)
            if os.path.lexists(clone):  # planted while the clone was being made
                raise Stop(f"git: clone path exists: {clone}; the runner does not delete it, a human decides")
            try:
                os.rename(temp, clone)
            except OSError as error:
                raise Stop(f"git: cannot move the clone into {clone}: {error}") from None
        except BaseException:
            with contextlib.suppress(Stop):
                self.remove_clone(temp)
            raise

    def _build_clone(self, clone: pathlib.Path, branch: str, sha: str) -> None:
        root = self.cfg.control_root
        self.git(None, "clone", "--no-hardlinks", "--no-tags", str(root), str(clone))
        self.git(clone, "remote", "remove", "origin")
        self.git(clone, "checkout", "-q", "-b", branch, sha)
        for key in ("user.name", "user.email"):
            value = self._exec(["git", *GIT_FLAGS, "-C", str(root), "config", "--get", key], root, None,
                               GIT_ENV_IDENTITY)
            if value.returncode == 0 and value.output.strip():
                self.git(clone, "config", key, value.output.strip())

    def read_blocked(self, clone: pathlib.Path) -> str | None:
        """The first line of the worker's BLOCKED.md, or None when there is none.
        Plain file I/O: a regular file only (never followed through a symlink), size-capped."""
        path = clone / "BLOCKED.md"
        try:
            info = os.lstat(path)
        except FileNotFoundError:
            return None
        except OSError as error:
            return f"cannot inspect BLOCKED.md: {error}"
        if not stat.S_ISREG(info.st_mode):
            return "BLOCKED.md is not a regular file"
        try:
            fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
            with os.fdopen(fd, "rb") as handle:
                data = handle.read(BLOCKED_LIMIT)
        except OSError as error:
            return f"cannot read BLOCKED.md: {error}"
        return ls.clean_text(first_line(data.decode("utf-8", "replace")))

    def fetch_branch(self, clone: pathlib.Path, branch: str) -> tuple[str | None, str]:
        """Fetch the worker's branch into the controlling repository (the command runs
        from there, not in the clone). Returns (commit sha, "") or (None, reason)."""
        root = self.cfg.control_root
        fetched = self.run_git(root, "fetch", "--no-tags", str(clone), f"refs/heads/{branch}")
        if fetched.returncode != 0:
            return None, first_line(fetched.output)
        head = self.run_git(root, "rev-parse", "--verify", "-q", "FETCH_HEAD^{commit}")
        if head.returncode != 0:
            return None, "the fetched ref is not a commit"
        return head.output.strip(), ""

    def keep_branch(self, branch: str, sha: str) -> None:
        """Evidence: refs/heads/<branch> in the controlling repository (a stale one is replaced)."""
        self.git(self.cfg.control_root, "update-ref", f"refs/heads/{branch}", sha, fatal=True)

    # Protection -----------------------------------------------------------

    def protected_globs(self) -> list[str]:
        """protected_paths.txt plus the configuration's protected_extra_globs, read once, before
        the first worker starts (a worker that rewrites the file later changes nothing)."""
        if self._protected_globs is None:
            self._protected_globs = (ls.read_glob_file(self.cfg.state_dir / "protected_paths.txt")
                                     + list(self.cfg.protected_extra_globs))
        return list(self._protected_globs)

    def source_problem(self, base: str, head: str) -> str | None:
        """A tripwire (not a proof) against the plausible routes to std or to a forged test result:
        in a file the worker added or modified, `extern crate std`, or an inner attribute `#![`
        (those belong to the protected crate roots); in a new test crate (it links std), process
        exit or abort and libc. Returns `<path>:<line>: <what>` or None."""
        cfg = self.cfg
        pglobs = self.protected_globs()
        for status, _mode, path in sorted(self.changes(base, head), key=lambda change: change[2]):
            if status == "D" or not path.endswith(".rs") or ls.matches_any(path, pglobs):
                continue  # the source checks apply to Rust source only (a note may quote an attribute)
            text = self.git(cfg.control_root, "show", f"{head}:{path}")
            hits: list[tuple[int, str]] = []
            found = text.find(INNER_ATTRIBUTE)
            if found >= 0:
                hits.append((found, "an inner attribute `#![` belongs to the protected crate root"))
            is_test = ls.matches_any(path, cfg.new_test_globs) and not ls.matches_any(path, cfg.mutable_globs)
            if is_test:
                hits += [(m.start(), f"`{name}` is not allowed in a new test file")
                         for regex, name in TEST_FORBIDDEN for m in [regex.search(text)] if m]
            else:
                hits += [(m.start(), "`extern crate std` is not allowed") for m in [EXTERN_STD_RE.search(text)] if m]
            if hits:
                offset, what = min(hits)
                return f"{path}:{text.count(chr(10), 0, offset) + 1}: {what}"
        return None

    def _tree(self, ref: str) -> list[str]:
        out = self.git(self.cfg.control_root, "ls-tree", "-r", "--name-only", "-z", ref)
        return [path for path in out.split("\0") if path]

    def protected_set(self, base: str) -> set[str]:
        globs = self.protected_globs() + self.cfg.test_globs
        return {path for path in self._tree(base) if ls.matches_any(path, globs)}

    def changes(self, base: str, head: str) -> list[tuple[str, str, str]]:
        """(status, new mode, path) for every path that differs; renames are delete plus add."""
        raw = self.git(self.cfg.control_root, "diff", "--raw", "-z", "--no-renames", base, head)
        tokens = raw.split("\0")
        found = []
        for meta, path in zip(tokens[0::2], tokens[1::2]):
            if meta.startswith(":"):
                fields = meta[1:].split()
                found.append((fields[4][:1], fields[1], path))
        return found

    def violations(self, base: str, head: str) -> list[str]:
        """Paths the worker changed that it may not change (sorted)."""
        cfg = self.cfg
        pglobs = self.protected_globs()
        protected = self.protected_set(base)
        found: set[str] = set()
        for status, mode, path in self.changes(base, head):
            mutable = ls.matches_any(path, cfg.mutable_globs)
            if mode in SPECIAL_MODES or ls.matches_any(path, pglobs):
                found.add(path)
            elif status == "A":
                if not (mutable or ls.matches_any(path, cfg.new_test_globs)):
                    found.add(path)
            elif path in protected or not mutable:
                found.add(path)
        return sorted(found)

    @contextlib.contextmanager
    def scratch(self, head: str, base: str) -> Iterator[pathlib.Path]:
        """A detached worktree of `head` (controlling repository) whose protected paths
        come from `base` and are read-only. It lives in the runner-owned `scratch_root` (outside
        every directory the worker is told about). Git runs in it only here, before any code
        under test has run; afterwards the directory is deleted by the runner and `worktree
        prune` forgets it, so a rewritten `.git` of the tree is never used."""
        root = self.cfg.control_root
        parent = self.cfg.scratch_root
        if parent is not None:
            parent.mkdir(parents=True, exist_ok=True)
        temp = pathlib.Path(tempfile.mkdtemp(prefix="cairn-oracle-", dir=str(parent) if parent else None))
        tree = temp / "tree"
        try:
            self.git(root, "worktree", "add", "--detach", str(tree), head)
            paths = sorted(self.protected_set(base))
            for start in range(0, len(paths), CHUNK):
                self.git(tree, "checkout", base, "--", *paths[start:start + CHUNK])
            for path in paths:
                target = tree / path
                if target.is_file() and not target.is_symlink():
                    target.chmod(target.stat().st_mode & ~0o222)
            yield tree
        finally:
            self._remove_scratch(temp)
            pruned = self.run_git(root, "worktree", "prune")
            if pruned.returncode != 0:
                self.warn(f"git worktree prune failed: {first_line(pruned.output)}")

    def _remove_scratch(self, temp: pathlib.Path) -> None:
        try:
            _rmtree(temp)
        except OSError as error:
            self.warn(f"cannot delete the scratch directory {temp}: {error}")

    def _listing(self, ref: str) -> dict[str, tuple[str, str]]:
        """path -> (mode, object id) for every entry of `ref`, from the controlling repository."""
        out = self.git(self.cfg.control_root, "ls-tree", "-r", "-z", "--full-tree", ref)
        found = {}
        for entry in out.split("\0"):
            if entry:
                meta, _, path = entry.partition("\t")
                mode, _kind, oid = meta.split(" ")
                found[path] = (mode, oid)
        return found

    @staticmethod
    def _blob_id(data: bytes, like: str) -> str:
        """git's blob id of `data`, in the hash algorithm of the id `like` (40 or 64 digits)."""
        algorithm = hashlib.sha1 if len(like) == 40 else hashlib.sha256
        return algorithm(b"blob %d\0" % len(data) + data).hexdigest()

    def _protected_problem(self, tree: pathlib.Path, path: str, mode: str, oid: str) -> bool:
        """True if `path` in `tree` differs from the kept commit (content, mode, link, missing)."""
        current = tree
        for part in path.split("/")[:-1]:
            current = current / part
            if not stat.S_ISDIR(os.lstat(current).st_mode):
                return True
        full = tree / path
        info = os.lstat(full)
        if mode == "120000":
            return not stat.S_ISLNK(info.st_mode) or self._blob_id(os.readlink(full).encode(), oid) != oid
        if mode == "160000":
            return not stat.S_ISDIR(info.st_mode)
        if not stat.S_ISREG(info.st_mode) or bool(info.st_mode & 0o111) != (mode == "100755"):
            return True
        fd = os.open(full, os.O_RDONLY | os.O_NOFOLLOW)
        with os.fdopen(fd, "rb") as handle:
            return self._blob_id(handle.read(), oid) != oid

    def tampered(self, tree: pathlib.Path, base: str, head: str | None = None) -> str | None:
        """First protected path in `tree` that differs from `base`, else the first file that is
        in neither `base` nor `head`, is not under a mutable glob and is not configured build
        output (oracle_ignored_globs). Runs no git in `tree` (its `.git` is the code under test's
        to rewrite): hashes against the object ids listed from the controlling repository."""
        cfg = self.cfg
        kept = self._listing(base)
        known = set(kept) | (set(self._listing(head)) if head and head != base else set())
        globs = self.protected_globs() + cfg.test_globs
        for path in sorted(p for p in kept if ls.matches_any(p, globs)):
            try:
                if self._protected_problem(tree, path, *kept[path]):
                    return path
            except OSError:
                return path
        def unlistable(error: OSError) -> None:
            raise error  # a directory that cannot be listed could hide a new file

        for dirpath, dirnames, filenames in os.walk(tree, followlinks=False, onerror=unlistable):
            relative = os.path.relpath(dirpath, tree)
            if relative == ".":
                dirnames[:] = [name for name in dirnames if name != ".git"]
                filenames = [name for name in filenames if name != ".git"]
            dirnames.sort()
            for name in sorted(dirnames + filenames):
                rel = name if relative == "." else f"{relative}/{name}"
                if stat.S_ISDIR(os.lstat(os.path.join(dirpath, name)).st_mode) or rel in known:
                    continue
                if not ls.matches_any(rel, cfg.mutable_globs) and not ls.matches_any(rel, cfg.oracle_ignored_globs):
                    return rel
        return None
