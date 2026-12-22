"""Compile the reentrant LibRaw for local ARM64 builds in a selected Nikon HE mode.

LUKON_NIKON_HE selects the implementation: disabled (default) compiles
packaging/libraw/nikonhe-disabled.cpp; upstream compiles the pinned archive's
original nikonhe.cpp. Objects, libraw.a, the build record and its decoder are
isolated per mode. The source tree is always the checksum-verified clean
extraction, never a tree a Windows build modified in place.
"""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import hashlib
import os
import re
import shutil
import subprocess
import tarfile

root = Path(__file__).resolve().parents[1]
recipe = (root / "scripts/build_libraw.sh").read_text()
revision = re.search(r"(?m)^LIBRAW_SOURCE_REVISION=([a-f0-9]{40})$", recipe).group(1)
archive_sha256 = re.search(r"(?m)^LIBRAW_ARCHIVE_SHA256=([a-f0-9]{64})$", recipe).group(1)
upstream_sha256 = re.search(r"(?m)^NIKON_HE_UPSTREAM_SHA256=([a-f0-9]{64})$", recipe).group(1)
disabled_sha256 = re.search(r"(?m)^NIKON_HE_DISABLED_SHA256=([a-f0-9]{64})$", recipe).group(1)
cargo_revision = re.search(r'libraw_revision = "(.*?)"', (root / "Cargo.toml").read_text()).group(1)
if cargo_revision != revision:
    raise RuntimeError("Cargo.toml and scripts/build_libraw.sh pin different LibRaw revisions")

mode = (os.environ.get("LUKON_NIKON_HE") or "disabled").strip() or "disabled"
if mode not in ("disabled", "upstream"):
    raise SystemExit(f"LUKON_NIKON_HE must be 'disabled' or 'upstream' (got {mode!r})")
expected_decoder_sha256 = upstream_sha256 if mode == "upstream" else disabled_sha256


def sha256_file(path):
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


source = root / "work/tools/LibRaw"
source_stamp = source / "calibraw-source-revision.txt"
archive = root / "work/tools/libraw.tar.gz"
clean = (
    source_stamp.is_file()
    and source_stamp.read_text().strip() == f"{revision} {archive_sha256}"
    and (source / "src/decoders/nikonhe.cpp").is_file()
    and sha256_file(source / "src/decoders/nikonhe.cpp") == upstream_sha256
)
if not clean:
    if not archive.is_file() or sha256_file(archive) != archive_sha256:
        raise RuntimeError("Stage the checksum-verified LibRaw archive at work/tools/libraw.tar.gz first")
    if source.exists():
        shutil.rmtree(source)
    # Windows' tar/path modes can make directories created with a restrictive
    # mode unreadable in a sandbox; extract regular files with default modes.
    with tarfile.open(archive, "r:gz") as tar:
        for member in tar:
            parts = member.name.split("/", 1)
            if len(parts) != 2 or not parts[1] or not member.isfile():
                continue
            target = source.joinpath(*parts[1].split("/"))
            target.parent.mkdir(parents=True, exist_ok=True)
            with tar.extractfile(member) as input_file, open(target, "wb") as output_file:
                shutil.copyfileobj(input_file, output_file)
            os.utime(target, (member.mtime, member.mtime))
    if sha256_file(source / "src/decoders/nikonhe.cpp") != upstream_sha256:
        raise RuntimeError("The pinned LibRaw archive does not contain the expected upstream nikonhe.cpp")
    source_stamp.write_text(f"{revision} {archive_sha256}\n", encoding="ascii")

dest = root / "work/full/raw" / mode
bins = Path(os.environ["ANDROID_NDK_HOME"]) / "toolchains/llvm/prebuilt/windows-x86_64/bin"
make = (source / "Makefile.am").read_text().replace("\\\n", " ")
units = re.findall(r"src/[\w./-]+\.cpp", re.search(r"lib_libraw_a_SOURCES = (.*)", make).group(1))
if len(units) < 50 or "src/decoders/nikonhe.cpp" not in units:
    raise RuntimeError("Check pinned LibRaw source list")
for sub in ("lib", "obj", "include"):
    (dest / sub).mkdir(parents=True, exist_ok=True)
shutil.copytree(source / "libraw", dest / "include/libraw", dirs_exist_ok=True)

record = dest / "calibraw-nikon-he-build.txt"
# A failed compile must not leave the previous successful record in place.
if record.exists():
    record.unlink()


def compile_unit(unit):
    obj = dest / "obj" / (unit.replace("/", "_") + ".o")
    if unit == "src/decoders/nikonhe.cpp" and mode == "disabled":
        cpp = root / "packaging/libraw/nikonhe-disabled.cpp"
    else:
        cpp = source / unit
    if not obj.exists() or obj.stat().st_mtime < max(cpp.stat().st_mtime, Path(__file__).stat().st_mtime):
        subprocess.run([bins / "clang++.exe", "--target=aarch64-linux-android26", "-std=c++17",
                        "-fPIC", "-O3", "-w", "-DUSE_ZLIB", "-I.", "-Isrc/decoders",
                        "-c", cpp, "-o", obj], cwd=source, check=True)
    return obj


with ThreadPoolExecutor(5) as pool:
    objects = list(pool.map(compile_unit, units))
decoder_path = (root / "packaging/libraw/nikonhe-disabled.cpp"
                if mode == "disabled" else source / "src/decoders/nikonhe.cpp")
decoder_sha256 = sha256_file(decoder_path)
if decoder_sha256 != expected_decoder_sha256:
    raise RuntimeError(f"The selected {mode} decoder source does not match its pinned digest")
subprocess.run([bins / "llvm-ar.exe", "rcs", dest / "lib/libraw.a", *objects], check=True)
library_sha256 = sha256_file(dest / "lib/libraw.a")
record.write_text(
    "schema=1\n"
    f"mode={mode}\n"
    f"revision={revision}\n"
    f"decoder_sha256={decoder_sha256}\n"
    f"library_sha256={library_sha256}\n",
    encoding="ascii",
)
print("LibRaw ARM64", mode, len(units), "library_sha256=" + library_sha256)
