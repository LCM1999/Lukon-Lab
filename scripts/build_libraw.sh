#!/usr/bin/env bash
# Builds the pinned LibRaw commit into PREFIX for the desktop release builds
# (Linux AppImage, Windows, macOS). Released LibRaw packages lack cameras that
# master supports, such as the Sony A7 V and its ARW6 compression, so every
# platform builds this commit from source. Extra arguments go to ./configure.
#
# LibRaw's Nikon HE/HE* decoder reads intoPIX TicoRAW (JPEG XS), a
# patent-licensed codec. LUKON_NIKON_HE selects the implementation:
#   disabled (default)  swap in packaging/libraw/nikonhe-disabled.cpp, so
#                       those files open only for metadata/preview and are
#                       refused for editing.
#   upstream            compile the archive's original nikonhe.cpp; only for
#                       channels with an accepted build and authorization.
# Any other value is an error; an unspecified value stays disabled.
#
# Usage: scripts/build_libraw.sh PREFIX [CONFIGURE_ARG...]
set -euo pipefail

# Keep in sync with workspace.metadata.libraw_revision in Cargo.toml, the
# Android pin in android/app/src/main/cpp/CMakeLists.txt and the Flatpak
# manifest.
LIBRAW_SOURCE_REVISION=a9a14b1970d188c25dade81f8326ff00a6e33649
LIBRAW_ARCHIVE_SHA256=453b1311b4825cc1946f114b5a0bcf0d4ad62a52c667dd5cc8b2b70e28342020
NIKON_HE_UPSTREAM_SHA256=146ef6730983a505d24a994c73a32958d55332ec51db634b7c4b2c1af5cc5df3
NIKON_HE_DISABLED_SHA256=ec9f63ddd83858ce2eb4c23b0feca3cd7514522ad5d4d920ed1a7397151f8650

nikon_he="${LUKON_NIKON_HE:-disabled}"
case "$nikon_he" in
  disabled) decoder_sha256="$NIKON_HE_DISABLED_SHA256" ;;
  upstream) decoder_sha256="$NIKON_HE_UPSTREAM_SHA256" ;;
  *)
    echo "error: LUKON_NIKON_HE must be 'disabled' or 'upstream' (got '$nikon_he')" >&2
    exit 1
    ;;
esac

sha256_file() {
  sha256sum "$1" 2>/dev/null | cut -d' ' -f1 \
    || shasum -a 256 "$1" | cut -d' ' -f1
}

prefix="${1:?usage: scripts/build_libraw.sh PREFIX [CONFIGURE_ARG...]}"
shift

repository_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
workspace_revision="$(sed -n 's/^libraw_revision = "\(.*\)"$/\1/p' "$repository_root/Cargo.toml")"
if [ "$workspace_revision" != "$LIBRAW_SOURCE_REVISION" ]; then
  echo "error: Cargo.toml pins LibRaw '$workspace_revision', but this script pins $LIBRAW_SOURCE_REVISION" >&2
  exit 1
fi

nikon_he_stub="$repository_root/packaging/libraw/nikonhe-disabled.cpp"

# The pinned master commit reports version 0.23.0, which no release carries,
# so this stamp rather than pkg-config identifies the source a cached prefix
# was built from, and which Nikon HE implementation it was built with.
stamp="$prefix/share/calibraw/libraw-revision"
build_id="$LIBRAW_SOURCE_REVISION nikon_he=$nikon_he decoder=$decoder_sha256"
if [ -f "$prefix/lib/pkgconfig/libraw.pc" ] \
  && [ "$(cat "$stamp" 2>/dev/null || true)" = "$build_id" ]; then
  echo "Using cached LibRaw $build_id from $prefix"
  exit 0
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

python3 "$repository_root/scripts/bootstrap_download.py" \
  "https://github.com/LibRaw/LibRaw/archive/$LIBRAW_SOURCE_REVISION.tar.gz" \
  "$work/libraw.tar.gz" "$LIBRAW_ARCHIVE_SHA256"
mkdir "$work/source"
tar -xzf "$work/libraw.tar.gz" --strip-components=1 -C "$work/source"
decoder="$work/source/src/decoders/nikonhe.cpp"
if [ "$(sha256_file "$decoder")" != "$NIKON_HE_UPSTREAM_SHA256" ]; then
  echo "error: the pinned archive does not contain the expected upstream nikonhe.cpp" >&2
  exit 1
fi
if [ "$nikon_he" = disabled ]; then
  if [ "$(sha256_file "$nikon_he_stub")" != "$NIKON_HE_DISABLED_SHA256" ]; then
    echo "error: packaging/libraw/nikonhe-disabled.cpp does not match the pinned disabled decoder" >&2
    exit 1
  fi
  cp "$nikon_he_stub" "$decoder"
fi

jobs="$(nproc 2>/dev/null || sysctl -n hw.ncpu 2>/dev/null || echo 2)"
(
  cd "$work/source"
  autoreconf --install --force
  ./configure --prefix="$prefix" --disable-static --disable-examples "$@"
  make --jobs="$jobs"
  make install
)

mkdir -p "$(dirname "$stamp")"
printf '%s\n' "$build_id" > "$stamp"
echo "Installed LibRaw $build_id into $prefix"
