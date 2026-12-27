#!/usr/bin/env python3
"""One cold Cargo invocation or one bounded sequence of dependent steps."""
import contextlib
from collections import Counter
import functools
import hashlib
import json
import math
import os
from pathlib import Path
import re
import shutil
import socket
import stat
import subprocess
import sys
import tempfile
import time
import tomllib
import uuid

ROOT = Path(__file__).absolute().parents[1]
STATE = ROOT / ".rc-build"
OUT = STATE / "target"
WORK = STATE / "intermediate"
LEGACY = ROOT / "target"
TRASH = STATE / "pending"
# Says the staging tree is this wrapper's, from outside the tree Cargo deletes.
TRASH_OWNER = STATE / "pending-owner"
MANIFESTS = {ROOT / p for p in (
    "Cargo.toml", "crates/theme/Cargo.toml", "crates/components/Cargo.toml", "labs/Cargo.toml")}
COMMANDS = {"build", "check", "clippy", "test", "run", "bench", "doc", "rustc", "rustdoc"}
# The lints library code meets and test helpers may break, so the workspace table cannot hold them.
NO_PANICS = ("expect_used", "indexing_slicing", "panic", "panic_in_result_fn", "string_slice",
             "unwrap_used")
NATIVE_LOCKS = {".cargo-lock", ".cargo-build-lock", ".cargo-artifact-lock"}
RUSTDOC_MARK = ".rustdoc_fingerprint.json"
TRIPLE = re.compile(r"[a-zA-Z0-9_]+(?:\.[a-zA-Z0-9_]+)?(?:-[a-zA-Z0-9_.]+){2,}"
                    r"|wasm(?:32|64)(?:v1)?-(?:wasi(?:p\d+)?|none)")
TAG = b"Signature: 8a477f597d28d172789f06886806bc55\n# Private Cargo staging area.\n"
CARGO_TAG = b"Signature: 8a477f597d28d172789f06886806bc55\n# This file is a cache directory tag created by cargo."
GIB = 1 << 30


class Unsafe(RuntimeError):
    """Preflight or cleanup could not establish exclusive disposable ownership."""


def require(ok, message):
    if not ok:
        raise Unsafe(message)


def gib_setting(name, default):
    value = float(os.environ.get(name, default))
    require(math.isfinite(value) and value > 0, f"{name} must be positive and finite")
    return value


def capacity(required=0):
    free = shutil.disk_usage(ROOT).free
    if free < 20 * GIB:
        print(f"Warning: only {free / GIB:.2f} GiB free on {ROOT.anchor} (below 20 GiB)",
              file=sys.stderr, flush=True)
    require(free >= required * GIB,
            f"insufficient space for next stage: {free / GIB:.2f} GiB available, "
            f"{required:g} GiB required; free space or choose a smaller operation")
    return free


def report_size(size, label):
    budget = gib_setting("RC_BUILD_BUDGET_GIB", 8)
    print(f"{label}: {size:,} logical bytes ({size / GIB:.3f} GiB, "
          f"soft budget {budget:g} GiB)", flush=True)
    if size > budget * GIB:
        print("Warning: over budget; retain active stages and clean at the next cold start "
              "or use --clean when finished", file=sys.stderr, flush=True)


def account(totals, path, root, size):
    """Count logical bytes once per root. Diagnostic categories may overlap."""
    totals[root.name] += size
    parts = path.relative_to(root).parts
    for key in ("incremental", "examples", "web", "release", "wasm32-unknown-unknown"):
        if key in parts:
            totals[key] += size
    if path.suffix.lower() in {".pdb", ".dwp", ".dwo", ".debug"} or any(
            part.endswith(".dSYM") for part in parts):
        totals["symbols"] += size


def describe(totals):
    if totals:
        print("Logical bytes by root and category (overlap possible): " +
              ", ".join(f"{name}={totals[name]:,}" for name in sorted(totals)), flush=True)


def working_size():
    """Sample between stages only. Never evict a build's active dependencies."""
    totals = Counter()
    for root in (OUT, WORK):
        todo = [root]
        while todo:
            path = todo.pop()
            info = inspect(path)
            if info and stat.S_ISDIR(info.st_mode):
                todo.extend(path.iterdir())
            elif info:
                account(totals, path, root, info.st_size)
    describe(totals)
    return totals[OUT.name] + totals[WORK.name]


def inspect(path):
    """lstat first, including on Windows where junctions are not always symlinks."""
    try:
        info = path.lstat()
    except FileNotFoundError:
        return None
    require(not stat.S_ISLNK(info.st_mode) and not (getattr(info, "st_file_attributes", 0) & 1024),
            f"redirect in output path: {path}")
    require(stat.S_ISDIR(info.st_mode) or stat.S_ISREG(info.st_mode), f"special file: {path}")
    return info


def safe_chain(path):
    for parent in [*reversed(path.parents), path]:
        info = inspect(parent)
        if info and parent != path:
            require(stat.S_ISDIR(info.st_mode), f"not a directory: {parent}")
    require(path.resolve() == path, f"noncanonical path: {path}")


def reject_mounts(*roots):
    # Equal device numbers alone do not distinguish Linux bind mounts.
    info = Path("/proc/self/mountinfo")
    if sys.platform.startswith("linux") and info.exists():
        for row in info.read_text(encoding="utf-8", errors="surrogateescape").splitlines():
            name = re.sub(r"\\([0-7]{3})", lambda m: chr(int(m[1], 8)), row.split()[4])
            require(not any(Path(name).is_relative_to(root) for root in roots),
                    f"mounted output: {name}")


def reject_redirects(*paths):
    for path in paths:
        if inspect(path):
            require(path.is_dir(), f"not a directory: {path}")
            require(not os.path.ismount(path), f"mounted output: {path}")


def preflight():
    safe_chain(ROOT)
    reject_mounts(STATE)
    reject_redirects(STATE, OUT, WORK, TRASH)
    for variable in ("CARGO_HOME", "RUSTUP_HOME", "CARGO_INSTALL_ROOT"):
        if os.environ.get(variable):
            path = Path(os.environ[variable]).resolve()
            require(not any(path == base or base in path.parents for base in (LEGACY, STATE)),
                    f"{variable} points into local build storage: {path}")
    top = subprocess.check_output(["git", "-C", ROOT, "rev-parse", "--show-toplevel"], text=True)
    require(Path(top.rstrip()) == ROOT, "cannot establish workspace Git ownership")
    tracked = subprocess.check_output(
        ["git", "-C", ROOT, "ls-files", "-z", "--", "target", ".rc-build"],
        env={**os.environ, "GIT_OPTIONAL_LOCKS": "0"})
    require(not tracked, "tracked files found in build storage; relocate them before building")
    require((ROOT / "Cargo.toml").is_file(), "missing workspace Cargo.toml")


def publish(path, data):
    """Create `path` with all of `data` or not at all, even when the disk fills up."""
    # A pre-existing name could alias a file outside this checkout. Only ever
    # write through the handle we just created, even after a hard interruption.
    scratch = STATE / f"marker-{uuid.uuid4().hex}"
    stream = scratch.open("xb")
    try:
        with stream:
            stream.write(data)
        os.link(scratch, path)
    finally:
        scratch.unlink()


@contextlib.contextmanager
def exclusive():
    # OS locks can be disjoint on a shared Windows/WSL checkout. A second,
    # atomically-created marker excludes writers across the two platforms.
    STATE.mkdir(exist_ok=True)
    node = (sys.platform, socket.gethostname(), os.environ.get("WSL_DISTRO_NAME", ""))
    identity = hashlib.sha256(repr(node).encode()).hexdigest()
    lease = STATE / f"lease-{identity}"
    marker = STATE / "active"
    owner = f"managed-v1 {identity}\n".encode("ascii")
    busy = (f"another managed build may be active. Wait and retry. For a foreign or "
            f"unknown owner, verify all builders have stopped before inspecting {marker}")

    def ours():
        info = inspect(marker)
        return (info and stat.S_ISREG(info.st_mode) and info.st_size == len(owner)
                and marker.read_bytes() == owner)

    try:
        lease.touch(exist_ok=False)
    except FileExistsError:
        require(inspect(lease) and lease.is_file(), busy)
    with contextlib.ExitStack() as held:
        try:
            held.enter_context(native_lock(lease))
        except Unsafe as error:
            raise Unsafe(busy) from error
        if inspect(marker):
            # A local owner cannot still hold the exclusive OS lease. An active
            # orphaned Cargo child is independently detected by the profile locks.
            # An empty marker names no owner: an older wrapper ran out of disk space writing it.
            require(ours() or not marker.stat().st_size, busy)
            marker.unlink()
        try:
            publish(marker, owner)
        except FileExistsError as error:
            raise Unsafe(busy) from error
        try:
            yield
        finally:
            require(ours(), busy)
            marker.unlink()


@functools.cache
def win_create_file():
    """Bind CreateFileW once even while scanning thousands of artifacts."""
    import ctypes
    from ctypes import wintypes
    create = ctypes.WinDLL("kernel32", use_last_error=True).CreateFileW
    create.argtypes = [wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD,
                       ctypes.c_void_p, wintypes.DWORD, wintypes.DWORD, wintypes.HANDLE]
    create.restype = wintypes.HANDLE
    return create


def windows_open(path, access):
    import ctypes
    import msvcrt
    # Share DELETE so the verified directory can be renamed with this lock held.
    handle = win_create_file()(str(path), access, 7, None, 3, 0, None)
    if handle == ctypes.c_void_p(-1).value:
        raise ctypes.WinError(ctypes.get_last_error())
    return msvcrt.open_osfhandle(handle, os.O_RDWR)


@contextlib.contextmanager
def native_lock(path):
    """Probe and retain existing Cargo locks through inspection and handoff."""
    acquired = False
    try:
        if os.name == "nt":
            import msvcrt
            stream = os.fdopen(windows_open(path, 0xc0000000), "r+b")
        else:
            import fcntl
            stream = path.open("r+b")
        with stream:
            if os.name == "nt":
                msvcrt.locking(stream.fileno(), msvcrt.LK_NBLCK, 1)
            else:
                fcntl.flock(stream, fcntl.LOCK_EX | fcntl.LOCK_NB)
                fcntl.lockf(stream, fcntl.LOCK_EX | fcntl.LOCK_NB)
            acquired = True
            yield
    except OSError as error:
        if acquired:
            raise
        raise Unsafe(f"busy Cargo output {path}. Stop the owning build, IDE task or lab and retry: {error}") from error


def cargo_profile(path):
    """A release or debug directory in the mixed-use legacy tree needs its own Cargo lock."""
    info = inspect(path)
    if not info or not stat.S_ISDIR(info.st_mode):
        return False
    children = list(path.iterdir())
    if not any(child.name in NATIVE_LOCKS and inspect(child) and child.is_file() for child in children):
        return False
    for child in children:
        inspect(child)
        if child.is_dir():
            if child.name not in {"deps", "build", "incremental", "examples", ".fingerprint", "native"}:
                return False
        elif child.name not in NATIVE_LOCKS and child.suffix.lower() not in {
                ".rlib", ".rmeta", ".d", ".exe", ".dll", ".lib", ".exp",
                ".pdb", ".a", ".so", ".dylib", ".wasm"}:
            # A native Unix executable has a matching dependency file.
            if child.suffix or not child.with_suffix(".d").is_file():
                return False
    return True


def rustdoc_output(path):
    """Whether rustdoc wrote `path`: its shared files are there, and Cargo's note of it beside it."""
    mark = path.with_name(RUSTDOC_MARK)
    return bool(inspect(mark) and mark.is_file()
                and any(inspect(path / name) and (path / name).is_dir()
                        for name in ("static.files", "search.index")))


def legacy_outputs():
    """What Cargo itself wrote under `target/` at the root, which only `--clean` removes."""
    tag = LEGACY / "CACHEDIR.TAG"
    if not inspect(LEGACY):
        return []
    reject_mounts(LEGACY)
    reject_redirects(LEGACY)
    if not inspect(tag) or not tag.read_bytes().startswith(CARGO_TAG):
        print(f"Leaving {LEGACY} alone: it has no Cargo cache tag", flush=True)
        return []
    # The installed helper, reference checkout and unrelated files can all
    # coexist with Cargo's tag. A tag alone does not claim those siblings.
    generated = []
    metadata = []
    ambiguous = False
    profiles = {"debug", "release", "web"}
    for path in LEGACY.iterdir():
        if path == tag or path.name in {"ui-components-glyph-reference", "wasm-bindgen.exe"}:
            continue
        info = inspect(path)
        if info and stat.S_ISDIR(info.st_mode):
            if path.name in profiles and cargo_profile(path):
                generated.append(path)
                continue
            if TRIPLE.fullmatch(path.name) and path.name in built_in_targets():
                children = list(path.iterdir())
                if children and all(child.name in profiles and cargo_profile(child) for child in children):
                    generated.append(path)
                    continue
            if re.fullmatch(r"flycheck\d+", path.name) and all(
                    child.name in {"stdout", "stderr"} and inspect(child) and child.is_file()
                    for child in path.iterdir()):
                generated.append(path)
                continue
            # Cargo makes `tmp` for every integration test. A test may keep results there.
            if path.name == "tmp" and not any(path.iterdir()):
                generated.append(path)
                continue
            if path.name == "doc" and rustdoc_output(path):
                generated.append(path)
                continue
        elif path.name in {".rustc_info.json", RUSTDOC_MARK}:
            metadata.append(path)
            continue
        ambiguous = True
        print(f"Keeping unrecognized legacy output: {path}", flush=True)
    # Keep ownership metadata with skipped units. Otherwise detach the tag last
    # so an interrupted cleanup still recognizes the rest.
    return generated if ambiguous else [*generated, *metadata, tag]


def scan(base, stack, lock_dirs, totals=None):
    """The size of a tree this checkout may delete, whatever its files are called. Refuses
    redirects, mounts and files in use, and holds Cargo's locks, before anything moves."""
    total = 0
    device = ROOT.stat().st_dev
    todo = [base] if inspect(base) else []
    while todo:
        current = todo.pop()
        info = inspect(current)
        require(info is not None, f"output changed during scan: {current}")
        require(info.st_dev == device, f"mounted output: {current}")
        require(current.name.lower() != ".git" and current.suffix.lower() not in {".patch", ".diff"},
                f"possible work or review evidence in build output: {current}")
        if stat.S_ISDIR(info.st_mode):
            # Scan profile lock files first so ordinary Cargo activity is
            # detected before traversing any large incremental directory.
            todo.extend(sorted(current.iterdir(), key=lambda p: p.name in NATIVE_LOCKS))
            continue
        if current.name in NATIVE_LOCKS:
            stack.enter_context(native_lock(current))
            lock_dirs.update(current.parents)
        elif os.name == "nt":
            # Request DELETE access without deleting. Detect incompatible
            # handles before detaching even the first sibling directory.
            try:
                os.close(windows_open(current, 0x10000))
            except OSError as error:
                raise Unsafe(f"busy artifact {current}: {error}") from error
        elif os.name == "posix":
            # Unix lets clean unlink an in-use inode. Respect advisory locks.
            import fcntl
            try:
                with current.open("rb") as stream:
                    fcntl.flock(stream, fcntl.LOCK_EX | fcntl.LOCK_NB)
                    fcntl.lockf(stream, fcntl.LOCK_SH | fcntl.LOCK_NB)
            except OSError as error:
                raise Unsafe(f"busy artifact {current}: {error}") from error
        total += info.st_size
        if totals is not None:
            account(totals, current, base, info.st_size)
    return total


def cargo_env(target, work):
    return {**os.environ, "CARGO_TARGET_DIR": str(target), "CARGO_BUILD_TARGET_DIR": str(target),
            "CARGO_BUILD_BUILD_DIR": str(work), "CARGO_CACHE_RUSTC_INFO": "0"}


def cargo(args, target=OUT, work=WORK, *, compact=False, rustflags=(), **kwargs):
    # Config overrides win even if the caller inherited shared CI/Cargo output paths.
    config = []
    for key, path in (("target-dir", target), ("build-dir", work)):
        config.extend(["--config", f"build.{key}={json.dumps(path.as_posix(), ensure_ascii=False)}"])
    env = cargo_env(target, work)
    if compact:
        # Each isolated feature combination is visited just once in lint.
        env.setdefault("CARGO_PROFILE_DEV_INCREMENTAL", "false")
        env["RUSTDOCFLAGS"] = "-D warnings"
    if rustflags:
        # The encoded form, which wins over RUSTFLAGS, takes paths with spaces.
        given = env.get("CARGO_ENCODED_RUSTFLAGS")
        given = given.split("\x1f") if given else env.get("RUSTFLAGS", "").split()
        env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join([*given, *rustflags])
    return subprocess.run(["cargo", *config, *args], check=True, env=env, **kwargs)


def verify_paths(target, work):
    for path in [target, work]:
        safe_chain(path)
        require(path.is_relative_to(STATE), f"expected private output, got {path}")
    meta = cargo(["metadata", "--no-deps", "--format-version", "1", "--locked", "--offline",
                  "--manifest-path", ROOT / "Cargo.toml"], target, work, cwd=ROOT,
                 stdout=subprocess.PIPE)
    data = json.loads(meta.stdout)
    for key, expected in [("target_directory", target), ("build_directory", work),
                          ("workspace_root", ROOT)]:
        require(key in data and Path(data[key]) == expected,
                f"unexpected Cargo {key}: {data.get(key)} (expected {expected})")


def detach(source, destination, lock_dirs):
    # On Windows an open file prevents a parent directory rename even when
    # FILE_SHARE_DELETE is set. Move the locked file itself last, still held.
    if os.name == "nt" and source in lock_dirs:
        destination.mkdir()
        for child in sorted(source.iterdir(), key=lambda p: p.name in NATIVE_LOCKS):
            detach(child, destination / child.name, lock_dirs)
        source.rmdir()
    else:
        source.rename(destination)


def staging_mark(path):
    info = inspect(path)
    return bool(info and stat.S_ISREG(info.st_mode) and path.read_bytes() == TAG)


def pending_size(held):
    if not inspect(TRASH):
        return 0
    # A crash can leave an empty staging root. A name alone is never
    # sufficient proof that a nonempty tree belongs to this wrapper.
    if any(TRASH.iterdir()):
        # An interrupted cleanup may have deleted the tag inside before the rest.
        require(any(staging_mark(mark) for mark in (TRASH / "CACHEDIR.TAG", TRASH_OWNER)),
                f"unrecognized staging tag: nothing shows that this wrapper made {TRASH}. "
                "Inspect it, then delete it")
    # The extra old-<uuid> directory can take an ordinary Cargo path over
    # MAX_PATH. Use the extended path for the staging scan only, preserving
    # the canonical checkout paths used by Git, Cargo and the build lease.
    name = str(TRASH)
    if os.name == "nt" and not name.startswith("\\\\?\\"):
        name = "\\\\?\\" + ("UNC\\" + name[2:] if name.startswith("\\\\") else name)
    return scan(Path(name), held, set())


def clean(preview=False, legacy=False):
    start = time.monotonic()
    before = capacity()
    pending_work = STATE / "pending-work"
    require(not inspect(pending_work), f"unexpected pending workspace: {pending_work}")
    lock_dirs = set()
    with contextlib.ExitStack() as held:
        total = pending_size(held)
        old = legacy_outputs() if legacy else []
        sources = [p for p in (OUT, WORK, *old) if inspect(p)]
        totals = Counter()
        for source in sources:
            total += scan(source, held, lock_dirs, totals if source in (OUT, WORK) else None)
        print(f"{'Would clean' if preview else 'Cleaning'} {OUT} and {WORK}", flush=True)
        if old:
            print(f"{'--clean would also remove' if preview else 'Removing'} Cargo's output in {LEGACY}",
                  flush=True)
        describe(totals)
        report_size(total, "Disposable output")
        staged = bool(sources or inspect(TRASH))
        if not preview and staged:
            # Only mark the private staging root we created. Never add a
            # cache tag to the original directory.
            if not staging_mark(TRASH_OWNER):
                TRASH_OWNER.unlink(missing_ok=True)
                publish(TRASH_OWNER, TAG)
            TRASH.mkdir(exist_ok=True)
            if not inspect(TRASH / "CACHEDIR.TAG"):
                publish(TRASH / "CACHEDIR.TAG", TAG)
            storage = TRASH / f"old-{uuid.uuid4().hex}"
            storage.mkdir()
            for number, source in enumerate(sources):
                detach(source, storage / str(number), lock_dirs)
    if not preview and staged:
        # Pending is isolated. Native locks were held until the old outputs were detached.
        # Clean the complete staging root, without filtering profiles, packages or triples.
        verify_paths(TRASH, pending_work)
        reject_mounts(STATE)
        cargo(["clean", "--manifest-path", ROOT / "Cargo.toml", "--target-dir", TRASH],
              TRASH, pending_work, cwd=ROOT)
        for path in (TRASH, pending_work, OUT, WORK):
            if inspect(path):
                require(path.is_dir() and not any(path.iterdir()), f"cleanup incomplete: {path}")
                path.rmdir()
    if not preview:
        TRASH_OWNER.unlink(missing_ok=True)
        verify_paths(OUT, WORK)
        print(f"Volume free-space change during cleanup: {shutil.disk_usage(ROOT).free - before:+,} bytes",
              flush=True)
    action = "Eligible" if preview else "Cleaned"
    print(f"{action} {total:,} bytes in {time.monotonic() - start:.2f}s", flush=True)


@functools.cache
def built_in_targets():
    return set(subprocess.check_output(
        ["rustc", "--print", "target-list"], cwd=ROOT, text=True, timeout=20).splitlines())


def validate_target(value):
    require(TRIPLE.fullmatch(value) and value in built_in_targets(),
            f"expected a built-in Rust target triple, got {value!r}")


def validate(args):
    require(args and args[0] in COMMANDS, f"unsupported Cargo operation: {args[:1]}")
    i = 1
    while i < len(args):
        arg = args[i]
        if arg == "--" and args[0] not in {"rustc", "rustdoc"}:
            break
        key, separator, value = arg.partition("=")
        require(key not in {"--config", "--target-dir", "--build-dir", "--artifact-dir",
                            "--out-dir", "--workspace-path", "--lockfile-path", "-Z"}
                and not arg.startswith(("-Z", "@")), f"unsupported path/config override: {arg}")
        if key in {"--manifest-path", "-m", "--target", "--profile"}:
            if not separator:
                i += 1
                require(i < len(args), f"missing value for {key}")
                value = args[i]
            require(value, f"missing value for {key}")
            if key == "--target":
                validate_target(value)
            elif key == "--profile":
                require(value in {"dev", "release", "bench", "test", "web"},
                        f"unsupported workspace profile: {value}")
            else:
                require(".." not in Path(value).parts and Path(value).resolve() in MANIFESTS,
                        f"unsafe workspace manifest: {value}")
        elif args[0] in {"rustc", "rustdoc"} and (
                key in {"--emit", "--output", "--persist-doctests"}
                or arg.startswith(("-Cincremental=", "incremental=", "--codegen=incremental="))):
            raise Unsafe(f"unsafe compiler output argument: {arg}")
        elif arg.startswith("-m") or (args[0] in {"rustc", "rustdoc"} and arg.startswith("-o")):
            raise Unsafe(f"unsafe path argument: {arg}")
        i += 1


def stage(args, **kwargs):
    # Independent of the soft limit. Recheck after cleanup and between
    # stages in case another workspace has consumed the free space.
    capacity(gib_setting("RC_BUILD_MIN_FREE_GIB", 2 if args[0] in {"check", "clippy"} else 4))
    print("+ cargo", *args, flush=True)
    start = time.monotonic()
    cargo(args, **kwargs)
    print(f"Stage elapsed {time.monotonic() - start:.2f}s", flush=True)
    report_size(working_size(), "Active output")


WEB_FILES = ("rusty_labs.js", "rusty_labs_bg.wasm", "index.html")


def check_web_files(dest):
    safe_chain(dest)
    reject_mounts(dest)
    for name in WEB_FILES:
        output = dest / name
        info = inspect(output)
        require(not info or (stat.S_ISREG(info.st_mode) and info.st_nlink == 1),
                f"unsafe web destination: {output}")


@contextlib.contextmanager
def web_bundle(base, dest):
    """Finish all packaging tools in private storage before replacing any published file."""
    safe_chain(base)
    check_web_files(dest)
    with tempfile.TemporaryDirectory(dir=base, prefix="bundle-") as scratch:
        bundle = Path(scratch)
        yield bundle
        check_web_files(bundle)
        require({p.name for p in bundle.iterdir()} == set(WEB_FILES),
                f"expected the three web bundle files in {bundle}")
        check_web_files(dest)
        dest.mkdir(parents=True, exist_ok=True)
        with contextlib.ExitStack() as held:
            for name in WEB_FILES:
                if inspect(dest / name):
                    scan(dest / name, held, set())
            for name in WEB_FILES:
                (bundle / name).replace(dest / name)


def web(args, proof=False):
    require(set(args) <= {"--debug", "--wasm-opt"}, f"unsupported web arguments: {args}")
    triple = "wasm32-unknown-unknown"
    profile = "release" if "--debug" in args else "web"
    bindgen = shutil.which("wasm-bindgen") or LEGACY / "wasm-bindgen.exe"
    require(Path(bindgen).is_file(), "install wasm-bindgen-cli at the Cargo.lock version")
    version = re.search(r'name = "wasm-bindgen"\s+version = "([^"]+)"',
                        (ROOT / "Cargo.lock").read_text(encoding="utf-8"))[1]
    current = subprocess.check_output([bindgen, "--version"], text=True).strip()
    require(current == f"wasm-bindgen {version}", f"expected wasm-bindgen {version}, found {current}")
    if "--wasm-opt" in args:
        require(shutil.which("wasm-opt"), "--wasm-opt needs binaryen's wasm-opt on PATH")
    base = OUT / triple / profile
    dest = base / "bundle" if proof else ROOT / "dist" / "web"
    check_web_files(dest)
    # A panic location in a dependency carries its full path, the builder's home directory in it.
    # Fetching first makes sure that the registries' folders are there to name.
    stage(["fetch", "--locked", "--manifest-path", ROOT / "Cargo.toml", "--target", triple], cwd=ROOT)
    sources = Path(os.environ.get("CARGO_HOME") or Path.home() / ".cargo") / "registry" / "src"
    stage(["rustc", "--locked", "--manifest-path", ROOT / "Cargo.toml", "-p", "rusty-labs", "--lib",
           "--profile", profile, "--target", triple, "--crate-type", "cdylib"], cwd=ROOT,
          rustflags=[f"--remap-path-prefix={index}=/c" for index in sorted(sources.glob("*"))])
    capacity(1)
    strip = [] if "--debug" in args else ["--remove-name-section", "--remove-producers-section"]
    with web_bundle(base, dest) as bundle:
        subprocess.run([bindgen, "--target", "web", "--no-typescript", "--out-dir", bundle,
                        "--out-name", "rusty_labs", *strip, base / "rusty_labs.wasm"], check=True)
        check_web_files(bundle)
        shutil.copyfile(ROOT / "labs/web/index.html", bundle / "index.html")
        wasm = bundle / "rusty_labs_bg.wasm"
        if "--wasm-opt" in args:
            subprocess.run(["wasm-opt", "-Oz", "--enable-bulk-memory",
                            "--enable-nontrapping-float-to-int", "--enable-sign-ext",
                            "--enable-mutable-globals", "--enable-reference-types",
                            "--enable-multivalue", wasm, "-o", wasm], check=True)
    wasm = dest / "rusty_labs_bg.wasm"
    print(f"{wasm}: {wasm.stat().st_size:,} bytes", flush=True)


def features():
    """The component features that change its source, which lint checks one by one. The rest only
    pass on to a dependency."""
    crate = ROOT / "crates" / "components"
    table = tomllib.loads((crate / "Cargo.toml").read_text(encoding="utf-8"))["features"]
    named = set()
    for path in (crate / "src").rglob("*.rs"):
        named.update(re.findall(r'\bfeature\s*=\s*"([\w-]+)"', path.read_text(encoding="utf-8")))
    return [name for name in table if name in named and name not in {"default", "full"}]


def batch(name):
    wasm = ["--target", "wasm32-unknown-unknown"]
    if name == "smoke":
        return [["check", "--locked", "-p", "rusty-components", "-p", "rusty-theme",
                 "--no-default-features"],
                ["check", "--locked", "--workspace"],
                ["check", "--locked", "-p", "rusty-labs", "--lib", *wasm]]
    deny = ["--", "-D", "warnings"]
    # The defaults are the text fonts only: the tests need every widget family.
    full = ["--features", "rusty-components/full"]
    if name == "lint":
        # Clippy lints the theme too, with the features each stage gives it.
        components = ["clippy", "--locked", "-p", "rusty-components"]
        # Library code also proves its values instead of panicking; the helpers of tests/, which
        # `--lib` leaves out, may panic (docs/ANTI-SLOP.md).
        library = [*deny, *(part for lint in NO_PANICS for part in ("-D", f"clippy::{lint}"))]
        return [["clippy", "--locked", "--workspace", "--all-targets", *full, *deny],
                ["clippy", "--locked", "--workspace", "--lib", *full,
                 "--features", "rusty-components/persistence", *library],
                [*components, "--tests", "--features", "full,persistence", *deny],
                # Compile the optional screen reader on its native platform, including AT-SPI on Linux.
                ["clippy", "--locked", "-p", "rusty-labs", "--all-targets", "--features", "a11y", *deny],
                [*components, "--lib", *library],
                [*components, "--no-default-features", "--all-targets", *deny],
                *[[*components, "--lib", "--no-default-features", "--features", f, *library]
                  for f in features()],
                # The web's own code: the canvas emoji and the labs' entry.
                [*components, "-p", "rusty-labs", "--lib", *wasm, *library],
                [*components, "--lib", "--no-default-features", *wasm, *library],
                # The API documentation, on what the first stage checked.
                ["doc", "--locked", "--no-deps", "--workspace", "--all-features"]]
    if name == "verify":
        # The first stage links the native labs too; `--web` adds the web ones.
        return [["test", "--locked", "--workspace", *full],
                ["test", "--locked", "-p", "rusty-components", "-p", "rusty-theme",
                 "--no-default-features"],
                # The tests of saved state, which `full` leaves out, by the names they carry.
                ["test", "--locked", "-p", "rusty-components", "--features", "full,persistence",
                 "--lib", "--test", "it", "--", "saved", "composer_drafts", "restart"]]
    return None


def main(args):
    if args in (["-h"], ["--help"]) or not args:
        print("Usage: python tools/clean-build.py --preview | --clean | smoke [--repeat] | web [--debug] [--wasm-opt] | "
              "verify [--reduced] [--web] | lint | "
              "<build|check|clippy|test|bench|doc|run|rustc|rustdoc> [Cargo args...]")
        return 0 if args else 2
    preflight()
    if args == ["--preview"]:
        require(not inspect(STATE / "active"), "managed build is active; retry later")
        clean(preview=True, legacy=True)
        return 0
    if args == ["--clean"]:
        with exclusive():
            clean(legacy=True)
        return 0
    if "CARGO_BUILD_TARGET" in os.environ:
        validate_target(os.environ["CARGO_BUILD_TARGET"])
    gib_setting("RC_BUILD_MIN_FREE_GIB", 2)  # Reject malformed settings before cleanup.
    stages = batch(args[0])
    if stages:
        options = set(args[1:])
        require(not options or (args[0] == "verify" and options <= {"--web", "--reduced"})
                or (args[0] == "smoke" and options == {"--repeat"}),
                "unknown verification option")
        if "--repeat" in options:
            # An identical warm check under the same lease, with no extra cleanup.
            stages.insert(2, stages[1])
        if "--reduced" in options:
            stages = stages[1:]
        if "--web" in options:
            stages.append(["web"])
    elif args[0] == "web":
        require(set(args[1:]) <= {"--debug", "--wasm-opt"}, "unknown web option")
    else:
        validate(args)
    with exclusive():
        clean()
        begin = time.monotonic()
        try:
            if stages:
                for command in stages:
                    if command == ["web"]:
                        web([], proof=True)
                    else:
                        stage(command, cwd=ROOT, compact=args[0] == "lint")
            elif args[0] == "web":
                web(args[1:])
            else:
                # Preserve the caller's working directory and member selection
                # without compiling a different workspace from a foreign cwd.
                opts = args[1:args.index("--")] if "--" in args else args[1:]
                if not any(a.split("=", 1)[0] in {"--manifest-path", "-m"} for a in opts):
                    here = Path.cwd()
                    manifest = next((d / "Cargo.toml" for d in [here, *here.parents]
                                     if d / "Cargo.toml" in MANIFESTS), ROOT / "Cargo.toml")
                    args = [args[0], "--manifest-path", manifest, *args[1:]]
                stage(args)
        finally:
            print(f"Build elapsed {time.monotonic() - begin:.2f}s", flush=True)
        capacity()
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main(sys.argv[1:]))
    except subprocess.CalledProcessError as exc:
        sys.exit(exc.returncode if exc.returncode > 0 else 128 - exc.returncode)
    except (Unsafe, OSError, ValueError) as exc:
        print(f"clean-build: {exc}", file=sys.stderr)
        sys.exit(2)
    except KeyboardInterrupt:
        sys.exit(130)
