#!/usr/bin/env python3
"""One cold Cargo invocation or one bounded sequence of dependent steps."""
import contextlib
import functools
import hashlib
import importlib.util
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
import uuid

ROOT = Path(__file__).absolute().parents[1]
STATE = ROOT / ".rc-build"
OUT = STATE / "target"
WORK = STATE / "intermediate"
LEGACY = ROOT / "target"
TRASH = STATE / "pending"
MANIFESTS = {ROOT / p for p in (
    "Cargo.toml", "crates/theme/Cargo.toml", "crates/components/Cargo.toml", "labs/Cargo.toml")}
COMMANDS = {"build", "check", "clippy", "test", "run", "bench", "doc", "rustc", "rustdoc"}
FEATURES = ("charts data-views canvas compare codes rich-text math code conversation "
            "time-zones geist fallback-fonts monochrome-emoji color-emoji system-emoji pdf "
            "persistence system-time-zones").split()
NATIVE_LOCKS = {".cargo-lock", ".cargo-build-lock", ".cargo-artifact-lock"}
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


def working_size():
    """Sample between stages only. Never evict a build's active dependencies."""
    size = 0
    todo = [OUT, WORK]
    while todo:
        path = todo.pop()
        info = inspect(path)
        if info and stat.S_ISDIR(info.st_mode):
            todo.extend(path.iterdir())
        elif info:
            size += info.st_size
    return size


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


def publish(path, data, scratch):
    """Create `path` with all of `data` or not at all, even when the disk fills up."""
    scratch.write_bytes(data)
    try:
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
            publish(marker, owner, STATE / f"active-{identity}")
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
    # The installed helper and the reference checkout stay. The tag goes last, so an interrupted
    # cleanup still recognizes the rest.
    kept = {"ui-components-glyph-reference", "wasm-bindgen.exe"}
    return sorted((p for p in LEGACY.iterdir() if p.name not in kept), key=lambda p: p == tag)


def scan(base, stack, lock_dirs):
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


def pending_size(held):
    if not inspect(TRASH):
        return 0
    # A crash can leave an empty staging root. A name alone is never
    # sufficient proof that a nonempty tree belongs to this wrapper.
    if any(TRASH.iterdir()):
        tag = TRASH / "CACHEDIR.TAG"
        require(inspect(tag) and tag.read_bytes() == TAG, "unrecognized staging tag")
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
        for source in sources:
            total += scan(source, held, lock_dirs)
        print(f"{'Would clean' if preview else 'Cleaning'} {OUT} and {WORK}", flush=True)
        if old:
            print(f"{'--clean would also remove' if preview else 'Removing'} Cargo's output in {LEGACY}",
                  flush=True)
        report_size(total, "Disposable output")
        if not preview:
            # Only mark the private staging root we created. Never add a
            # cache tag to the original directory.
            TRASH.mkdir(exist_ok=True)
            if not inspect(TRASH / "CACHEDIR.TAG"):
                publish(TRASH / "CACHEDIR.TAG", TAG, STATE / "pending-tag")
            storage = TRASH / f"old-{uuid.uuid4().hex}"
            storage.mkdir()
            for number, source in enumerate(sources):
                detach(source, storage / str(number), lock_dirs)
    if not preview:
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
    dest = OUT / triple / profile / "bundle" if proof else ROOT / "dist" / "web"
    safe_chain(dest)
    # A panic location in a dependency carries its full path, the builder's home directory in it.
    # Fetching first makes sure that the registries' folders are there to name.
    stage(["fetch", "--locked", "--manifest-path", ROOT / "Cargo.toml", "--target", triple], cwd=ROOT)
    sources = Path(os.environ.get("CARGO_HOME") or Path.home() / ".cargo") / "registry" / "src"
    stage(["rustc", "--locked", "--manifest-path", ROOT / "Cargo.toml", "-p", "rusty-labs", "--lib",
           "--profile", profile, "--target", triple, "--crate-type", "cdylib"], cwd=ROOT,
          rustflags=[f"--remap-path-prefix={index}=/c" for index in sorted(sources.glob("*"))])
    capacity(1)
    dest.mkdir(parents=True, exist_ok=True)
    for name in ("rusty_labs.js", "rusty_labs_bg.wasm", "index.html"):
        output = dest / name
        safe_chain(output)
        info = inspect(output)
        require(not info or (stat.S_ISREG(info.st_mode) and info.st_nlink == 1),
                f"unsafe web destination: {output}")
    strip = [] if "--debug" in args else ["--remove-name-section", "--remove-producers-section"]
    subprocess.run([bindgen, "--target", "web", "--no-typescript", "--out-dir", dest, "--out-name",
                    "rusty_labs", *strip, OUT / triple / profile / "rusty_labs.wasm"], check=True)
    shutil.copyfile(ROOT / "labs/web/index.html", dest / "index.html")
    wasm = dest / "rusty_labs_bg.wasm"
    if "--wasm-opt" in args:
        subprocess.run(["wasm-opt", "-Oz", "--enable-bulk-memory",
                        "--enable-nontrapping-float-to-int", "--enable-sign-ext",
                        "--enable-mutable-globals", "--enable-reference-types",
                        "--enable-multivalue", wasm, "-o", wasm], check=True)
    print(f"{wasm}: {wasm.stat().st_size:,} bytes", flush=True)


def anti_slop(options):
    """One Clippy run with the ratcheted lints on, read by tools/anti-slop/check.py."""
    script = ROOT / "tools" / "anti-slop" / "check.py"
    spec = importlib.util.spec_from_file_location("anti_slop_check", script)
    check = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(check)
    lints = [arg for lint in sorted(check.CLIPPY_RATCHET) for arg in ("-W", lint)]
    args = ["clippy", "--locked", "--workspace", "--all-targets", "--features",
            "rusty-components/full", "--message-format=json", "--", *lints]
    with tempfile.TemporaryDirectory(prefix="rc-anti-slop-") as scratch:
        report = Path(scratch) / "clippy.json"
        with report.open("w", encoding="utf-8") as out:
            stage(args, cwd=ROOT, compact=True, stdout=out)
        subprocess.run([sys.executable, "-B", str(script), "--clippy", str(report), *options],
                       check=True, cwd=ROOT)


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
        components = ["clippy", "--locked", "-p", "rusty-components"]
        return [["clippy", "--locked", "--workspace", "--all-targets", *full, *deny],
                [*components, "--lib", "--features", "full,persistence", *deny],
                [*components, "--lib", *deny],
                [*components, "--no-default-features", "--all-targets", *deny],
                *[[*components, "--lib", "--no-default-features", "--features", f, *deny]
                  for f in FEATURES],
                # The web's own code: the canvas emoji and the labs' entry.
                [*components, "-p", "rusty-labs", "--lib", *wasm, *deny],
                [*components, "--lib", "--no-default-features", *wasm, *deny],
                # The lints that still have findings, held per file (docs/ANTI-SLOP.md).
                ["anti-slop"]]
    if name == "anti-slop":
        return [["anti-slop"]]
    if name == "verify":
        return [["test", "--locked", "--workspace", *full],
                ["build", "--locked", "-p", "rusty-labs", "--bin", "rusty-labs"],
                ["build", "--locked", "-p", "rusty-labs", "--lib", *wasm],
                ["test", "--locked", "-p", "rusty-components", "-p", "rusty-theme",
                 "--no-default-features"]]
    return None


def main(args):
    if args in (["-h"], ["--help"]) or not args:
        print("Usage: python tools/clean-build.py --preview | --clean | smoke | web [--debug] [--wasm-opt] | "
              "verify [--reduced] [--web] | lint | anti-slop [--update | --accept] | "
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
                or (args[0] == "anti-slop" and len(options) == 1
                    and options <= {"--update", "--accept"}),
                "unknown verification option")
        if "--reduced" in options:
            # The reduced matrix runs the component tests without default features
            # and keeps the full native and WASM lab build configuration.
            stages = stages[1:]
        if "--web" in options:
            stages.insert(-1, ["web"])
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
                    elif command == ["anti-slop"]:
                        anti_slop(args[1:] if args[0] == "anti-slop" else [])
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
