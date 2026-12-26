#!/bin/sh
set -eu

GHOSTTY_REVISION="332b2aefc6e72d363aa93ab6ecfc86eeeeb5ed28"
GHOSTTY_TAG="v1.3.1"
ZIG_VERSION="0.15.2"

SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
STUDIO_DIR=$(CDPATH= cd -- "$SCRIPT_DIR/.." && pwd)
VENDOR_DIR="$STUDIO_DIR/src-tauri/vendor/libghostty"
CACHE_DIR="${MUXED_LIBGHOSTTY_CACHE_DIR:-$HOME/.cache/ticketry/libghostty}"
SOURCE_DIR="$CACHE_DIR/ghostty"
ZIG_DIR="$CACHE_DIR/zig-$ZIG_VERSION"
BUILD_RECIPE=$(cat "$SCRIPT_DIR/prepare-libghostty.sh" "$SCRIPT_DIR/libghostty-macos-static.patch" | shasum -a 256 | awk '{print $1}')
PREBUILT_DIR="$CACHE_DIR/prebuilt/$(uname -m)-$GHOSTTY_REVISION-$BUILD_RECIPE"

case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) ZIG_ARCHIVE="zig-aarch64-macos-$ZIG_VERSION" ;;
  Darwin-x86_64) ZIG_ARCHIVE="zig-x86_64-macos-$ZIG_VERSION" ;;
  *)
    echo "Skipping native libghostty preparation: macOS only"
    exit 0
    ;;
esac

is_valid_staged_dir() {
  dir="$1"
  [ -f "$dir/REVISION" ] &&
    [ "$(tr -d '\r\n' < "$dir/REVISION")" = "$GHOSTTY_REVISION" ] &&
    [ -f "$dir/BUILD_RECIPE" ] &&
    [ "$(tr -d '\r\n' < "$dir/BUILD_RECIPE")" = "$BUILD_RECIPE" ] &&
    [ -f "$dir/include/ghostty.h" ] &&
    [ -f "$dir/lib/libghostty.a" ] &&
    [ -d "$dir/resources/ghostty" ] &&
    [ -d "$dir/resources/terminfo" ]
}

has_no_crash_handler() {
  lib="$1"
  if command -v nm >/dev/null 2>&1; then
    native_symbols=$(nm "$lib" 2>/dev/null || true)
    if printf '%s\n' "$native_symbols" | grep -Eq 'sentry_init|sentry_backend|google_breakpad'; then
      return 1
    fi
  fi
  return 0
}

copy_dir() {
  src="$1"
  dst="$2"
  if [ "$(uname -s)" = "Darwin" ] && cp -cR "$src" "$dst" 2>/dev/null; then
    return 0
  fi
  rm -rf "$dst"
  cp -R "$src" "$dst"
}

if is_valid_staged_dir "$VENDOR_DIR"; then
  echo "Prepared libghostty $GHOSTTY_TAG ($GHOSTTY_REVISION) is current"
  exit 0
fi

if is_valid_staged_dir "$PREBUILT_DIR" &&
    has_no_crash_handler "$PREBUILT_DIR/lib/libghostty.a"; then
  mkdir -p "$(dirname "$VENDOR_DIR")"
  rm -rf "$VENDOR_DIR"
  copy_dir "$PREBUILT_DIR" "$VENDOR_DIR"
  echo "Prepared libghostty $GHOSTTY_TAG ($GHOSTTY_REVISION) from prebuilt cache"
  exit 0
fi

if [ ! -x "$ZIG_DIR/zig" ]; then
  mkdir -p "$CACHE_DIR"
  ARCHIVE_PATH="$CACHE_DIR/$ZIG_ARCHIVE.tar.xz"
  curl -fL "https://ziglang.org/download/$ZIG_VERSION/$ZIG_ARCHIVE.tar.xz" -o "$ARCHIVE_PATH"
  tar -xf "$ARCHIVE_PATH" -C "$CACHE_DIR"
  mv "$CACHE_DIR/$ZIG_ARCHIVE" "$ZIG_DIR"
fi

if [ ! -d "$SOURCE_DIR/.git" ]; then
  git clone https://github.com/ghostty-org/ghostty.git "$SOURCE_DIR"
fi

git -C "$SOURCE_DIR" fetch --depth 1 origin "$GHOSTTY_TAG"
git -C "$SOURCE_DIR" checkout --detach "$GHOSTTY_REVISION"
if git -C "$SOURCE_DIR" apply --check "$SCRIPT_DIR/libghostty-macos-static.patch"; then
  git -C "$SOURCE_DIR" apply "$SCRIPT_DIR/libghostty-macos-static.patch"
elif ! git -C "$SOURCE_DIR" apply --reverse --check "$SCRIPT_DIR/libghostty-macos-static.patch"; then
  echo "libghostty cache contains changes other than the expected build patch: $SOURCE_DIR" >&2
  exit 1
fi

if ! xcrun --find metal >/dev/null 2>&1 &&
    [ -d /Applications/Xcode.app/Contents/Developer ]; then
  DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
  export DEVELOPER_DIR
fi
if ! xcrun --find metal >/dev/null 2>&1; then
  echo "building libghostty requires Xcode with the Metal compiler" >&2
  exit 1
fi

SDKROOT=$(xcrun --show-sdk-path)
export SDKROOT
export ZIG_GLOBAL_CACHE_DIR="$CACHE_DIR/zig-global-cache"

(
  cd "$SOURCE_DIR"
  "$ZIG_DIR/zig" build \
    -Dapp-runtime=none \
    -Demit-xcframework=false \
    -Demit-macos-app=false \
    -Dsentry=false \
    -Doptimize=ReleaseFast
)

# Ticketry collects OS-native reports. An embedded exception handler consumes
# faults before macOS can record them and makes a crash look like a normal exit.
if ! has_no_crash_handler "$SOURCE_DIR/zig-out/lib/libghostty.a"; then
  echo "libghostty still contains an embedded crash handler; refusing to stage it" >&2
  exit 1
fi

mkdir -p "$VENDOR_DIR/include" "$VENDOR_DIR/lib"
cp "$SOURCE_DIR/zig-out/include/ghostty.h" "$VENDOR_DIR/include/ghostty.h"
cp "$SOURCE_DIR/zig-out/lib/libghostty.a" "$VENDOR_DIR/lib/libghostty.a"
rm -rf "$VENDOR_DIR/resources"
mkdir -p "$VENDOR_DIR/resources"
cp -R "$SOURCE_DIR/zig-out/share/ghostty" "$VENDOR_DIR/resources/ghostty"
cp -R "$SOURCE_DIR/zig-out/share/terminfo" "$VENDOR_DIR/resources/terminfo"
printf '%s\n' "$GHOSTTY_REVISION" > "$VENDOR_DIR/REVISION"
printf '%s\n' "$BUILD_RECIPE" > "$VENDOR_DIR/BUILD_RECIPE"

if [ ! -e "$PREBUILT_DIR" ]; then
  mkdir -p "$(dirname "$PREBUILT_DIR")"
  PREBUILT_TMP="$PREBUILT_DIR.tmp.$$"
  rm -rf "$PREBUILT_TMP"
  if copy_dir "$VENDOR_DIR" "$PREBUILT_TMP"; then
    if [ -e "$PREBUILT_DIR" ] || ! mv "$PREBUILT_TMP" "$PREBUILT_DIR" 2>/dev/null; then
      rm -rf "$PREBUILT_TMP"
    fi
  else
    rm -rf "$PREBUILT_TMP"
  fi
fi

echo "Prepared libghostty $GHOSTTY_TAG ($GHOSTTY_REVISION)"
