"""Compile the same reentrant, Nikon HE-disabled LibRaw for local ARM64 builds."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import os
import re
import shutil
import subprocess

root = Path(__file__).resolve().parents[1]
source = root / "work/tools/LibRaw"
dest = root / "work/full/raw"
bins = Path(os.environ["ANDROID_NDK_HOME"]) / "toolchains/llvm/prebuilt/windows-x86_64/bin"
revision = re.search(r'libraw_revision = "(.*?)"', (root / "Cargo.toml").read_text()).group(1)
if (source / "lukon-revision.txt").read_text().strip() != revision:
    raise RuntimeError("Stage pinned LibRaw with scripts/lukon-windows.ps1 first")
make = (source / "Makefile.am").read_text().replace("\\\n", " ")
units = re.findall(r"src/[\w./-]+\.cpp", re.search(r"lib_libraw_a_SOURCES = (.*)", make).group(1))
if len(units) < 50 or "src/decoders/nikonhe.cpp" not in units:
    raise RuntimeError("Check pinned LibRaw source list")
for sub in ("lib", "obj", "include"):
    (dest / sub).mkdir(parents=True, exist_ok=True)
shutil.copytree(source / "libraw", dest / "include/libraw", dirs_exist_ok=True)


def compile_unit(unit):
    obj = dest / "obj" / (unit.replace("/", "_") + ".o")
    cpp = root / "packaging/libraw/nikonhe-disabled.cpp" if unit == "src/decoders/nikonhe.cpp" else source / unit
    if not obj.exists() or obj.stat().st_mtime < max(cpp.stat().st_mtime, Path(__file__).stat().st_mtime):
        subprocess.run([bins / "clang++.exe", "--target=aarch64-linux-android26", "-std=c++17",
                        "-fPIC", "-O3", "-w", "-DUSE_ZLIB", "-I.", "-Isrc/decoders",
                        "-c", cpp, "-o", obj], cwd=source, check=True)
    return obj


with ThreadPoolExecutor(5) as pool:
    objects = list(pool.map(compile_unit, units))
subprocess.run([bins / "llvm-ar.exe", "rcs", dest / "lib/libraw.a", *objects], check=True)
print("LibRaw ARM64", len(objects))
