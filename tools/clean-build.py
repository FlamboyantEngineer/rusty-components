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
EVIDENCE = STATE / "preview-inputs"
MANIFESTS = {ROOT / p for p in (
    "Cargo.toml", "crates/theme/Cargo.toml", "crates/components/Cargo.toml", "labs/Cargo.toml")}
COMMANDS = {"build", "check", "clippy", "test", "run", "bench", "doc", "rustc", "rustdoc"}
FEATURES = ("charts data-views canvas compare codes rich-text math code conversation "
            "time-zones geist fallback-fonts monochrome-emoji color-emoji system-emoji pdf pdf-cmaps "
            "persistence system-time-zones").split()
NATIVE_LOCKS = {".cargo-lock", ".cargo-build-lock", ".cargo-artifact-lock"}
TRIPLE = re.compile(r"[a-zA-Z0-9_]+(?:\.[a-zA-Z0-9_]+)?(?:-[a-zA-Z0-9_.]+){2,}"
                    r"|wasm(?:32|64)(?:v1)?-(?:wasi(?:p\d+)?|none)")
PROFILE = {"debug", "release", "web", "test", "bench"}
SCRATCH = re.compile(r"tree-preview-[0-9a-f]{32}")
REPORT = re.compile(r"(?:chat-settings|check|components-merge-check|components-tree-(?:check|final)"
                    r"|preview|sync-shell|tree-(?:dark|light))-[a-f0-9]{32}\.(log|err)")
PICTURE = re.compile(r"tree-(dark|light)-[a-f0-9]{32}\.png")
TAG = b"Signature: 8a477f597d28d172789f06886806bc55\n# Private Cargo staging area.\n"
CONTROL = {".rustc_info.json", "CACHEDIR.TAG", ".rustdoc_fingerprint.json"}
FILES = {".o", ".obj", ".rlib", ".rmeta", ".d", ".pdb", ".exe", ".a", ".dll", ".lib",
         ".exp", ".so", ".dylib", ".wasm", ".bc", ".dwp", ".dwo", ".s", ".ll",
         ".ilk", ".dep", ".def", ".mir", ".rsp"}
GENERATED = {"version.expr", "linker-arguments", "linker-arguments.rsp", "output", "root-output",
             "stdout", "stderr", "invoked.timestamp"}
GENERATORS = {
    "config.rs": {"x11-dl"},
    "category.rs": {"unicode-general-category"},
    "private.rs": {"serde", "serde_core", "serde_json", "thiserror"},
    "private_test.rs": {"serde_json"},
    "egl_bindings.rs": {"glutin_egl_sys"},
    "glx_bindings.rs": {"glutin_glx_sys"},
    "glx_extra_bindings.rs": {"glutin_glx_sys"},
    "wgl_bindings.rs": {"glutin_wgl_sys"},
    "wgl_extra_bindings.rs": {"glutin_wgl_sys"},
    "gl_bindings.rs": {"gl"},
    "webgl_exts.rs": {"khronos_api"},
}
PROTECTED = {".git", ".hg", ".svn", ".cargo", ".rustup", "node_modules", "fixtures",
             "baselines", "snapshots", "reference", "dist", "specs", "registry", "checkouts",
             "cargo.toml", "cargo.lock", "rust-toolchain", "rust-toolchain.toml"}
TOOLS = {"wasm-bindgen", "wasm-bindgen.exe", "rustup", "rustup.exe", "rustc", "rustc.exe",
         "cargo", "cargo.exe"}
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


def reject_mounts():
    # Equal device numbers alone do not distinguish Linux bind mounts.
    info = Path("/proc/self/mountinfo")
    if sys.platform.startswith("linux") and info.exists():
        for row in info.read_text(encoding="utf-8", errors="surrogateescape").splitlines():
            name = re.sub(r"\\([0-7]{3})", lambda m: chr(int(m[1], 8)), row.split()[4])
            require(not any(Path(name).is_relative_to(root) for root in (LEGACY, STATE)),
                    f"mounted output: {name}")


def preflight():
    safe_chain(ROOT)
    reject_mounts()
    for path in (LEGACY, STATE, OUT, WORK, TRASH, EVIDENCE):
        if inspect(path):
            require(path.is_dir(), f"not a directory: {path}")
            require(not os.path.ismount(path), f"mounted output: {path}")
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
            require(ours(), busy)
            marker.unlink()
        try:
            with marker.open("xb") as file:
                file.write(owner)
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


def generated(parts, path):
    """Recognise Cargo's legacy and 1.100 layouts. Unknown data stops the whole build."""
    name = parts[-1]
    ext = Path(name).suffix
    if len(parts) == 1:
        return name in CONTROL
    if TRIPLE.fullmatch(parts[0]) and not SCRATCH.fullmatch(parts[0]):
        parts = parts[1:]
    if len(parts) == 1:
        return name in CONTROL
    root = parts[0]
    if SCRATCH.fullmatch(root):
        return len(parts) == 2 and (name in {
            "preview.exe", "preview.pdb"
        } or re.fullmatch(r"preview\.[\w.-]+\.rcgu\.o", name))
    if root == "doc":
        if "static.files" in parts and re.fullmatch(
                r"(?:[\w.-]*LICENSE[\w.-]*|COPYRIGHT)-[0-9a-f]{8}\.(?:txt|md)", name):
            return True
        return ext in {".html", ".js", ".css", ".svg", ".woff2", ".woff", ".ico",
                       ".png", ".ttf"} or name in {".lock", "COPYRIGHT.txt", "LICENSE-APACHE.txt",
                                                  "LICENSE-MIT.txt"}
    if root == "tmp":
        return ext in FILES
    if root == "cargo-timings":
        return re.fullmatch(r"cargo-timing[\w.-]*\.html", name)
    if parts[:2] in (("web", "bundle"), ("release", "bundle")):
        return len(parts) == 3 and name in {"rusty_labs.js", "rusty_labs_bg.wasm", "index.html"}
    if root not in PROFILE:
        return False
    if name in NATIVE_LOCKS | CONTROL:
        return True
    if "incremental" in parts:
        return ext in {".o", ".obj", ".bin", ".lock", ".rmeta"}
    if "fingerprint" in parts or ".fingerprint" in parts:
        if ext and ext != ".json":
            return name == "invoked.timestamp"
        return re.fullmatch(
            r"(?:dep-|output-)?(?:run-|test-|doc-)?(?:build-script|lib|bin|example|bench|test)-[\w.-]+", name)
    # Only known generators can own a Rust source in their hashed OUT_DIR.
    if name in GENERATORS:
        if parts[1] != "build" or parts[-2] != "out":
            return False
        if len(parts) == 6:
            unit, digest = parts[2:4]
        elif len(parts) == 5:
            unit, _, digest = parts[2].rpartition("-")
        else:
            return False
        if unit not in GENERATORS[name] or not re.fullmatch(r"[a-f0-9]{16}", digest):
            return False
        prefix = {"config.rs": b"pub mod config { pub mod libdir {",
                  "private.rs": b"#[doc(hidden)]\npub mod __private",
                  "private_test.rs": b"#[allow(unused_imports)]\nuse serde_json::__private",
                  "category.rs": b"use crate::GeneralCategory;"}.get(name)
        if prefix:
            with path.open("rb") as stream:
                return stream.read(128).replace(b"\r\n", b"\n").startswith(prefix)
        return True
    if "build" in parts and name in GENERATED:
        return True
    # rustc writes a long type it shortened in a diagnostic beside the unit's output.
    if (len(parts) == 6 and parts[1] == "build" and parts[4] == "out"
            and re.fullmatch(r"[a-f0-9]{16}", parts[3])
            and re.fullmatch(rf"\w+-{parts[3]}\.long-type-\d+\.txt", name)):
        return True
    # Cargo's legacy layout keeps those notes in deps/, beside the unit's own files.
    if (len(parts) == 3 and parts[1] == "deps"
            and re.fullmatch(r"\w+-[a-f0-9]{16}\.long-type-\d+\.txt", name)):
        return True
    if any(s.startswith("rustc") for s in parts) and ext in {".natvis", ".rc"}:
        return True
    if len(parts) > 2 and parts[1] not in {"build", "deps", "examples", "native", "bundle"}:
        return False
    if ext in FILES:
        return True
    # Cargo gives un-hashed Unix examples a matching dependency file.
    if len(parts) == 3 and parts[1] == "examples" and re.fullmatch(r"[\w-]+", name):
        return path.with_suffix(".d").is_file()
    # Cargo 1.100 places some Unix binaries inside the hashed unit's out/
    # without a filename hash. Check the layout and binary signature together.
    if (len(parts) == 6 and parts[1] == "build" and parts[4] == "out"
            and re.fullmatch(r"[a-f0-9]{16}", parts[3]) and not ext):
        with path.open("rb") as file:
            return file.read(4) in {b"\x7fELF", b"\xcf\xfa\xed\xfe", b"\xfe\xed\xfa\xcf"}
    # Native executables with no suffix on Unix.
    return name in {"rusty-labs", "build-script-build"} or (
        ("out" in parts or "deps" in parts or "examples" in parts or "build" in parts)
        and re.fullmatch(r"[\w-]+-[a-f0-9]{16}", name))


def candidates(base):
    if not inspect(base):
        return
    for item in base.iterdir():
        info = inspect(item)
        require(info is not None, f"output changed during scan: {item}")
        if base == LEGACY:
            # Installed helper and dependency checkout are never cleanup roots.
            if item.name == "ui-components-glyph-reference" and stat.S_ISDIR(info.st_mode):
                continue
            if item.name == "wasm-bindgen.exe" and stat.S_ISREG(info.st_mode):
                continue
        yield item


def scan(base, stack, archives, lock_dirs):
    """Validate every entry before moving anything, even for a failed previous clean."""
    total = 0
    device = ROOT.stat().st_dev
    selected = []
    if not inspect(base):
        return selected, total
    for path in candidates(base):
        selected.append(path)
        parts = [path]
        while parts:
            current = parts.pop()
            info = inspect(current)
            require(info is not None, f"output changed during scan: {current}")
            rel = current.relative_to(base).parts
            require(info.st_dev == device, f"mounted output: {current}")
            require(current.name.casefold() not in PROTECTED, f"protected input: {current}")
            if stat.S_ISDIR(info.st_mode):
                if len(rel) == 1:
                    require(current.name in PROFILE | {"doc", "tmp", "cargo-timings"}
                            or SCRATCH.fullmatch(current.name) or TRIPLE.fullmatch(current.name),
                            f"unknown output directory: {current}")
                # Scan profile lock files first so ordinary Cargo activity is
                # detected before traversing any large incremental directory.
                children = list(current.iterdir())
                parts.extend(p for p in children if p.name not in NATIVE_LOCKS)
                parts.extend(p for p in children if p.name in NATIVE_LOCKS)
                continue
            require(current.name.casefold() not in TOOLS, f"installed tool: {current}")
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
            if (base == LEGACY and ((len(rel) == 2 and SCRATCH.fullmatch(rel[0]) and
                                   current.name in {"example.rs", "light.png", "dark.png",
                                                    "build.log", "light.log", "dark.log", "args.txt"})
                                   or (len(rel) == 1 and (PICTURE.fullmatch(current.name)
                                                         or REPORT.fullmatch(current.name))))):
                dest = EVIDENCE.joinpath(*rel)
                safe_chain(dest)
                require(not inspect(dest), f"preview preservation conflict: {dest}")
                archives.append((current, dest))
                continue
            require(generated(rel, current), f"unknown or protected file: {current}")
            total += info.st_size
    return selected, total


def cargo_env(target, work):
    return {**os.environ, "CARGO_TARGET_DIR": str(target), "CARGO_BUILD_TARGET_DIR": str(target),
            "CARGO_BUILD_BUILD_DIR": str(work), "CARGO_CACHE_RUSTC_INFO": "0"}


def cargo(args, target=OUT, work=WORK, *, compact=False, **kwargs):
    # Config overrides win even if the caller inherited shared CI/Cargo output paths.
    config = []
    for key, path in (("target-dir", target), ("build-dir", work)):
        config.extend(["--config", f"build.{key}={json.dumps(path.as_posix(), ensure_ascii=False)}"])
    env = cargo_env(target, work)
    if compact:
        # Each isolated feature combination is visited just once in lint.
        env.setdefault("CARGO_PROFILE_DEV_INCREMENTAL", "false")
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
    total = 0
    if inspect(TRASH):
        tag = TRASH / "CACHEDIR.TAG"
        # A crash can leave an empty staging root. A name alone is never
        # sufficient proof that a nonempty tree belongs to this wrapper.
        if any(TRASH.iterdir()):
            require(inspect(tag) and tag.read_bytes() == TAG, "unrecognized staging tag")
        for child in TRASH.iterdir():
            if child.name == "CACHEDIR.TAG":
                continue
            require(inspect(child) and child.is_dir() and re.fullmatch(r"old-[a-f0-9]{32}", child.name),
                    f"foreign content in pending cleanup: {child}")
            # The extra old-<uuid> directory can take an ordinary Cargo path over
            # MAX_PATH. Use the extended path for the staging scan only, preserving
            # the canonical checkout paths used by Git, Cargo and the build lease.
            if os.name == "nt" and not str(child).startswith("\\\\?\\"):
                name = str(child)
                if name.startswith("\\\\"):
                    name = "UNC\\" + name[2:]
                child = Path("\\\\?\\" + name)
            _, size = scan(child, held, [], set())
            total += size
    return total


def clean(preview=False):
    start = time.monotonic()
    before = capacity()
    total = 0
    pending_work = STATE / "pending-work"
    require(not inspect(pending_work), f"unexpected pending workspace: {pending_work}")
    moves, archives, lock_dirs = [], [], set()
    with contextlib.ExitStack() as held:
        total += pending_size(held)
        for base in (LEGACY, OUT, WORK):
            entries, size = scan(base, held, archives, lock_dirs)
            total += size
            if entries:
                moves.append((base, entries))
        for source, dest in archives:
            print(f"Preserve {source} as {dest}", flush=True)
        print(f"{'Would clean' if preview else 'Cleaning'} {OUT} and {WORK}", flush=True)
        report_size(total, "Disposable output")
        for base, entries in moves:
            if base == LEGACY:
                print("Legacy generated outputs:", ", ".join(
                    str(p) for p in entries if p.is_dir()), flush=True)
        if not preview:
            TRASH.mkdir(exist_ok=True)
            # Only mark the private staging root we created after validating
            # every entry. Never add a cache tag to the original directory.
            tag = TRASH / "CACHEDIR.TAG"
            if not inspect(tag):
                with tag.open("xb") as cache:
                    cache.write(TAG)
            for source, dest in archives:
                dest.parent.mkdir(exist_ok=True, parents=True)
                safe_chain(dest)
                require(not inspect(dest), f"refusing to overwrite {dest}")
                source.rename(dest)
            for base, entries in moves:
                storage = TRASH / f"old-{uuid.uuid4().hex}"
                storage.mkdir()
                for item in entries:
                    if base == LEGACY and (PICTURE.fullmatch(item.name) or REPORT.fullmatch(item.name)):
                        continue
                    require(inspect(item), f"output disappeared: {item}")
                    detach(item, storage / item.name, lock_dirs)
    if not preview:
        # Pending is isolated. Native locks were held until the old outputs were detached.
        # Clean the complete staging root, without filtering profiles, packages or triples.
        verify_paths(TRASH, pending_work)
        # Repeat the complete validation in the isolated tree. An unexpected
        # file added during handoff must never be handed to Cargo's recursive clean.
        reject_mounts()
        with contextlib.ExitStack() as held:
            require(pending_size(held) == total, "output changed during handoff")
        require(not inspect(pending_work), f"unexpected build directory: {pending_work}")
        cargo(["clean", "--manifest-path", ROOT / "Cargo.toml", "--target-dir", TRASH],
              TRASH, pending_work, cwd=ROOT)
        for path in (TRASH, pending_work, OUT, WORK):
            if inspect(path):
                require(path.is_dir() and not any(path.iterdir()), f"cleanup incomplete: {path}")
                path.rmdir()
        require(not list(candidates(LEGACY)), "new unmanaged output appeared during cleanup; stop the writer")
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
    stage(["rustc", "--locked", "--manifest-path", ROOT / "Cargo.toml", "-p", "rusty-labs", "--lib",
           "--profile", profile, "--target", triple, "--crate-type", "cdylib"], cwd=ROOT)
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
        clean(preview=True)
        return 0
    if args == ["--clean"]:
        with exclusive():
            clean()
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
