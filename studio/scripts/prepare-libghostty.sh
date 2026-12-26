#!/bin/sh
set -eu

GHOSTTY_REVISION="332b2aefc6e72d363aa93ab6ecfc86eeeeb5ed28"
GHOSTTY_TAG="v1.3.1"
ZIG_VERSION="0.15.2"

SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
STUDIO_DIR=$(CDPATH= cd -- "$SCRIPT_DIR/.." && pwd)
VENDOR_DIR="$STUDIO_DIR/src-tauri/vendor/libghostty"
CACHE_DIR="${MUXED_LIBGHOSTTY_CACHE_DIR:-$HOME/.cache/ticketry/libghostty}"
ZIG_DIR="$CACHE_DIR/zig-$ZIG_VERSION"

ARCH=$(uname -m)
case "$(uname -s)-$ARCH" in
  Darwin-arm64) ZIG_ARCHIVE="zig-aarch64-macos-$ZIG_VERSION" ;;
  Darwin-x86_64) ZIG_ARCHIVE="zig-x86_64-macos-$ZIG_VERSION" ;;
  *)
    echo "Skipping native libghostty preparation: macOS only"
    exit 0
    ;;
esac

fail() {
  echo "$1" >&2
  exit 1
}

# Without these a library cannot be checked, so none may be used.
for tool in nm ar lipo xcrun shasum; do
  command -v "$tool" >/dev/null 2>&1 ||
    fail "cannot verify libghostty: $tool is not available"
done

# --- Cache identity: architecture, revision, SDK and build recipe -----------

if ! xcrun --find metal >/dev/null 2>&1 &&
    [ -d /Applications/Xcode.app/Contents/Developer ]; then
  DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
  export DEVELOPER_DIR
fi
SDKROOT=$(xcrun --show-sdk-path)
SDK_VERSION=$(xcrun --show-sdk-version)
[ -n "$SDKROOT" ] && [ -n "$SDK_VERSION" ] || fail "cannot identify the macOS SDK"
SDK_BUILD=$(xcrun --show-sdk-build-version 2>/dev/null) || SDK_BUILD="unknown"
# The command line tools alone have no xcodebuild.
XCODE_VERSION=$(xcodebuild -version 2>/dev/null) || XCODE_VERSION="none"
XCODE_VERSION=$(printf '%s\n' "$XCODE_VERSION" | awk '{ printf "%s%s", separator, $NF; separator = "-" }')
SDK=$(printf '%s' "$(basename "$SDKROOT" .sdk)-$SDK_VERSION-$SDK_BUILD-xcode-$XCODE_VERSION" |
  tr -c 'A-Za-z0-9._-' '_')

# process-lock.sh is left out: it cannot change the library.
BUILD_RECIPE=$(cat "$SCRIPT_DIR/prepare-libghostty.sh" "$SCRIPT_DIR/libghostty-macos-static.patch" | shasum -a 256 | awk '{print $1}')
[ -n "$BUILD_RECIPE" ] || fail "cannot fingerprint the libghostty build recipe"

CACHE_KEY="$ARCH-$GHOSTTY_REVISION-$SDK-$BUILD_RECIPE"
PREBUILT_DIR="$CACHE_DIR/prebuilt/$CACHE_KEY"
# Each recipe patches and builds its own checkout, so no other branch's patch
# can reach it.
WORK_DIR="$CACHE_DIR/work/$CACHE_KEY"
SOURCE_DIR="$WORK_DIR/ghostty"

VENDOR_TMP="$VENDOR_DIR.tmp.$$"
PREBUILT_TMP="$PREBUILT_DIR.tmp.$$"
ZIG_TMP="$ZIG_DIR.tmp.$$"

# --- Locks ------------------------------------------------------------------

# CACHE_LOCK guards Zig, prebuilt/ and the staged vendor directory, and is held
# only briefly. BUILD_LOCK is held for a whole build, but only stops others
# building the same recipe. Take BUILD_LOCK first when both are needed.
CACHE_LOCK="$CACHE_DIR/.lock"
BUILD_LOCK="$CACHE_DIR/work/$CACHE_KEY.lock"
. "$SCRIPT_DIR/process-lock.sh"

cleanup() {
  rm -rf "$VENDOR_TMP" "$PREBUILT_TMP" "$ZIG_TMP"
  for lock in "$CACHE_LOCK" "$BUILD_LOCK"; do
    release_lock "$lock"
    release_lock "$lock.break"
  done
}
trap cleanup EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM

# --- Validation and staging -------------------------------------------------

# Every libghostty function that src-tauri/native calls.
REQUIRED_SYMBOLS="ghostty_app_free ghostty_app_new ghostty_app_set_color_scheme \
ghostty_app_tick ghostty_config_finalize ghostty_config_free ghostty_config_get \
ghostty_config_load_cli_args ghostty_config_load_file ghostty_config_new ghostty_init \
ghostty_surface_binding_action ghostty_surface_complete_clipboard_request \
ghostty_surface_config_new ghostty_surface_draw ghostty_surface_free \
ghostty_surface_ime_point ghostty_surface_key ghostty_surface_key_is_binding \
ghostty_surface_mouse_button ghostty_surface_mouse_captured ghostty_surface_mouse_pos \
ghostty_surface_mouse_scroll ghostty_surface_new ghostty_surface_preedit \
ghostty_surface_set_content_scale ghostty_surface_set_focus ghostty_surface_set_size \
ghostty_surface_size ghostty_surface_userdata"

# Succeeds only on proof: the file is an archive `nm` can read, it defines the
# libghostty API, it holds no crash handler, and it is built for this machine.
#
# Ticketry collects OS-native reports. An embedded exception handler consumes
# faults before macOS can record them and makes a crash look like a normal exit.
is_verified_library() {
  lib="$1"
  if ! ar -t "$lib" >/dev/null 2>&1; then
    echo "$lib is not a readable archive" >&2
    return 1
  fi
  if ! native_symbols=$(nm "$lib" 2>/dev/null); then
    echo "nm could not read $lib" >&2
    return 1
  fi
  if ! missing=$(printf '%s\n' "$native_symbols" | awk -v required="$REQUIRED_SYMBOLS" '
    $2 == "T" { sub(/^_/, "", $3); defined[$3] = 1 }
    END {
      count = split(required, names, " ")
      for (i = 1; i <= count; i++) if (!(names[i] in defined)) printf " %s", names[i]
    }'); then
    echo "could not check the symbols of $lib" >&2
    return 1
  fi
  if [ -n "$missing" ]; then
    echo "$lib does not define the libghostty API; missing:$missing" >&2
    return 1
  fi
  # Only 1 means `grep` searched everything and found nothing.
  crash_handler=0
  printf '%s\n' "$native_symbols" |
    grep -E 'sentry_init|sentry_backend|google_breakpad' >/dev/null || crash_handler=$?
  case "$crash_handler" in
    1) ;;
    0)
      echo "$lib contains an embedded crash handler" >&2
      return 1
      ;;
    *)
      echo "could not search $lib for a crash handler (grep exited $crash_handler)" >&2
      return 1
      ;;
  esac
  if ! architectures=$(lipo -archs "$lib" 2>/dev/null); then
    echo "lipo could not read $lib" >&2
    return 1
  fi
  case " $architectures " in
    *" $ARCH "*) return 0 ;;
  esac
  echo "$lib is built for '$architectures', not $ARCH" >&2
  return 1
}

records() {
  [ -f "$1" ] && [ "$(tr -d '\r\n' < "$1")" = "$2" ]
}

has_valid_contents() {
  dir="$1"
  records "$dir/ARCH" "$ARCH" &&
    records "$dir/SDK" "$SDK" &&
    [ -s "$dir/include/ghostty.h" ] &&
    [ -s "$dir/lib/libghostty.a" ] &&
    [ -f "$dir/resources/ghostty/shell-integration/zsh/ghostty-integration" ] &&
    [ -f "$dir/resources/terminfo/78/xterm-ghostty" ] &&
    is_verified_library "$dir/lib/libghostty.a"
}

# REVISION and BUILD_RECIPE are the stamp: present only on complete contents.
is_valid_staged_dir() {
  records "$1/REVISION" "$GHOSTTY_REVISION" &&
    records "$1/BUILD_RECIPE" "$BUILD_RECIPE" &&
    has_valid_contents "$1"
}

# Clones on APFS, copies elsewhere. The destination must not exist.
copy_dir() {
  cp -cR "$1" "$2" 2>/dev/null && return 0
  rm -rf "$2"
  cp -R "$1" "$2"
}

# Replaces the generated files in the worktree with the prebuilt ones, or
# removes the prebuilt library when it does not validate. Needs CACHE_LOCK.
#
# The directory itself stays, because Git tracks .gitignore and README.md in
# it. The stamp goes first and returns last, so an interrupted replacement
# reads as unprepared, both here and in build.rs.
#
# Callers test the result, which turns `set -e` off in here, so every step that
# can fail says so.
install_from_prebuilt() {
  [ -d "$PREBUILT_DIR" ] || return 1
  mkdir -p "$VENDOR_DIR" || fail "cannot create $VENDOR_DIR"
  # Killed preparations leave these: staging happens under the lock.
  rm -rf "$VENDOR_DIR".tmp.*
  copy_dir "$PREBUILT_DIR" "$VENDOR_TMP" || fail "cannot copy libghostty from $PREBUILT_DIR"
  if ! is_valid_staged_dir "$VENDOR_TMP"; then
    echo "Discarding damaged prebuilt libghostty: $PREBUILT_DIR" >&2
    rm -rf "$VENDOR_TMP" "$PREBUILT_DIR"
    return 1
  fi
  # A clone keeps the cached file's old time, which Cargo would read as unchanged.
  touch "$VENDOR_TMP/REVISION" "$VENDOR_TMP/lib/libghostty.a" || fail "cannot update $VENDOR_TMP"

  rm -f "$VENDOR_DIR/REVISION" "$VENDOR_DIR/BUILD_RECIPE" || fail "cannot replace $VENDOR_DIR"
  mkdir "$VENDOR_TMP/replaced" || fail "cannot update $VENDOR_TMP"
  for entry in include lib resources ARCH SDK; do
    if [ -e "$VENDOR_DIR/$entry" ]; then
      mv "$VENDOR_DIR/$entry" "$VENDOR_TMP/replaced/$entry" || fail "cannot replace $VENDOR_DIR/$entry"
    fi
    mv "$VENDOR_TMP/$entry" "$VENDOR_DIR/$entry" || fail "cannot stage $VENDOR_DIR/$entry"
  done
  has_valid_contents "$VENDOR_DIR" || fail "$VENDOR_DIR did not pass verification after staging"
  # build.rs reads REVISION alone, so it is the last.
  for entry in BUILD_RECIPE REVISION; do
    mv "$VENDOR_TMP/$entry" "$VENDOR_DIR/$entry" || fail "cannot stage $VENDOR_DIR/$entry"
  done
  rm -rf "$VENDOR_TMP"
}

# --- Preparation ------------------------------------------------------------

finish_if_staged() {
  if is_valid_staged_dir "$VENDOR_DIR"; then
    echo "Prepared libghostty $GHOSTTY_TAG ($GHOSTTY_REVISION) is current"
    exit 0
  fi
}

# Needs CACHE_LOCK. Another preparation may have finished while this one waited
# for it, in this worktree or in another.
finish_if_available() {
  finish_if_staged
  if install_from_prebuilt; then
    echo "Prepared libghostty $GHOSTTY_TAG ($GHOSTTY_REVISION) from prebuilt cache"
    exit 0
  fi
}

finish_if_staged
acquire_lock "$CACHE_LOCK"
finish_if_available
release_lock "$CACHE_LOCK"

xcrun --find metal >/dev/null 2>&1 ||
  fail "building libghostty requires Xcode with the Metal compiler"

acquire_lock "$BUILD_LOCK"
acquire_lock "$CACHE_LOCK"
finish_if_available
if [ ! -x "$ZIG_DIR/zig" ]; then
  # Only interrupted runs leave these: extraction happens under the lock.
  rm -rf "$ZIG_DIR" "$ZIG_DIR".tmp.*
  mkdir -p "$ZIG_TMP"
  curl -fL "https://ziglang.org/download/$ZIG_VERSION/$ZIG_ARCHIVE.tar.xz" -o "$ZIG_TMP/$ZIG_ARCHIVE.tar.xz"
  tar -xf "$ZIG_TMP/$ZIG_ARCHIVE.tar.xz" -C "$ZIG_TMP"
  mv "$ZIG_TMP/$ZIG_ARCHIVE" "$ZIG_DIR"
  rm -rf "$ZIG_TMP"
fi
release_lock "$CACHE_LOCK"

rm -rf "$WORK_DIR" "$PREBUILT_DIR".tmp.*
mkdir -p "$WORK_DIR"
git clone --depth 1 --branch "$GHOSTTY_TAG" https://github.com/ghostty-org/ghostty.git "$SOURCE_DIR"
git -C "$SOURCE_DIR" checkout --detach "$GHOSTTY_REVISION"
git -C "$SOURCE_DIR" apply "$SCRIPT_DIR/libghostty-macos-static.patch"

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

is_verified_library "$SOURCE_DIR/zig-out/lib/libghostty.a" ||
  fail "the libghostty build did not pass verification; refusing to stage it"

mkdir -p "$PREBUILT_TMP/include" "$PREBUILT_TMP/lib" "$PREBUILT_TMP/resources"
cp "$SOURCE_DIR/zig-out/include/ghostty.h" "$PREBUILT_TMP/include/ghostty.h"
cp "$SOURCE_DIR/zig-out/lib/libghostty.a" "$PREBUILT_TMP/lib/libghostty.a"
cp -R "$SOURCE_DIR/zig-out/share/ghostty" "$PREBUILT_TMP/resources/ghostty"
cp -R "$SOURCE_DIR/zig-out/share/terminfo" "$PREBUILT_TMP/resources/terminfo"
printf '%s\n' "$GHOSTTY_REVISION" > "$PREBUILT_TMP/REVISION"
printf '%s\n' "$BUILD_RECIPE" > "$PREBUILT_TMP/BUILD_RECIPE"
printf '%s\n' "$ARCH" > "$PREBUILT_TMP/ARCH"
printf '%s\n' "$SDK" > "$PREBUILT_TMP/SDK"

acquire_lock "$CACHE_LOCK"
rm -rf "$PREBUILT_DIR"
mv "$PREBUILT_TMP" "$PREBUILT_DIR"
install_from_prebuilt || fail "the new libghostty build could not be staged"
rm -rf "$WORK_DIR"

echo "Prepared libghostty $GHOSTTY_TAG ($GHOSTTY_REVISION)"
