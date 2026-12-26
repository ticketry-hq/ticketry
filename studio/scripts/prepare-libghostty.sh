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
for tool in nm lipo xcrun shasum; do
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

BUILD_RECIPE=$(cat "$SCRIPT_DIR/prepare-libghostty.sh" "$SCRIPT_DIR/libghostty-macos-static.patch" | shasum -a 256 | awk '{print $1}')
[ -n "$BUILD_RECIPE" ] || fail "cannot fingerprint the libghostty build recipe"

CACHE_KEY="$ARCH-$GHOSTTY_REVISION-$SDK-$BUILD_RECIPE"
PREBUILT_DIR="$CACHE_DIR/prebuilt/$CACHE_KEY"
# Each recipe patches and builds its own checkout, so no other branch's patch
# can reach it.
WORK_DIR="$CACHE_DIR/work/$CACHE_KEY"
SOURCE_DIR="$WORK_DIR/ghostty"

VENDOR_TMP="$VENDOR_DIR.tmp.$$"
VENDOR_OLD="$VENDOR_DIR.old.$$"
PREBUILT_TMP="$PREBUILT_DIR.tmp.$$"
ZIG_TMP="$ZIG_DIR.tmp.$$"

# --- Locks ------------------------------------------------------------------

# CACHE_LOCK guards Zig, prebuilt/ and the staged vendor directory, and is held
# only briefly. BUILD_LOCK is held for a whole build, but only stops others
# building the same recipe. Take BUILD_LOCK first when both are needed.
CACHE_LOCK="$CACHE_DIR/.lock"
BUILD_LOCK="$CACHE_DIR/work/$CACHE_KEY.lock"
LOCK_TIMEOUT_SECONDS=3600
# An owner writes its PID right after creating the lock; one still missing
# after this long means the owner died in between.
OWNERLESS_LOCK_SECONDS=10

# Usage: lock_is_stale LOCK SECONDS_WITHOUT_AN_OWNER
lock_is_stale() {
  owner=$(cat "$1/pid" 2>/dev/null) || owner=""
  if [ -z "$owner" ]; then
    [ "$2" -ge "$OWNERLESS_LOCK_SECONDS" ]
  else
    ! ps -p "$owner" >/dev/null 2>&1
  fi
}

acquire_lock() {
  lock="$1"
  waited=0
  ownerless=0
  mkdir -p "$(dirname "$lock")"
  until mkdir "$lock" 2>/dev/null; do
    if lock_is_stale "$lock" "$ownerless"; then
      # One waiter at a time re-checks and removes it. Otherwise a slow waiter
      # could remove the lock a faster one has just taken.
      if mkdir "$lock.break" 2>/dev/null; then
        if lock_is_stale "$lock" "$ownerless"; then
          rm -rf "$lock"
        fi
        rmdir "$lock.break"
        ownerless=0
        continue
      fi
    fi
    if [ -s "$lock/pid" ]; then ownerless=0; else ownerless=$((ownerless + 1)); fi
    [ "$waited" -lt "$LOCK_TIMEOUT_SECONDS" ] ||
      fail "timed out waiting for $lock; if no preparation is running, delete it and $lock.break"
    if [ "$waited" -eq 0 ]; then
      echo "Waiting for another libghostty preparation ($lock)"
    fi
    waited=$((waited + 1))
    sleep 1
  done
  printf '%s\n' "$$" > "$lock/pid"
}

# Does nothing unless this process owns the lock.
release_lock() {
  if [ "$(cat "$1/pid" 2>/dev/null)" = "$$" ]; then
    rm -rf "$1"
  fi
}

cleanup() {
  if [ -e "$VENDOR_OLD" ] && [ ! -e "$VENDOR_DIR" ]; then
    mv "$VENDOR_OLD" "$VENDOR_DIR"
  fi
  rm -rf "$VENDOR_TMP" "$VENDOR_OLD" "$PREBUILT_TMP" "$ZIG_TMP"
  release_lock "$CACHE_LOCK"
  release_lock "$BUILD_LOCK"
}
trap cleanup EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM

# --- Validation and staging -------------------------------------------------

# Succeeds only on proof: `nm` read the archive, it defines the libghostty API,
# it holds no crash handler, and it is built for this machine.
#
# Ticketry collects OS-native reports. An embedded exception handler consumes
# faults before macOS can record them and makes a crash look like a normal exit.
is_verified_library() {
  lib="$1"
  if ! native_symbols=$(nm "$lib" 2>/dev/null); then
    echo "nm could not read $lib" >&2
    return 1
  fi
  if ! printf '%s\n' "$native_symbols" | grep -E ' T _?ghostty_app_new$' >/dev/null; then
    echo "$lib does not define the libghostty API" >&2
    return 1
  fi
  if printf '%s\n' "$native_symbols" | grep -E 'sentry_init|sentry_backend|google_breakpad' >/dev/null; then
    echo "$lib contains an embedded crash handler" >&2
    return 1
  fi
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

is_valid_staged_dir() {
  dir="$1"
  records "$dir/REVISION" "$GHOSTTY_REVISION" &&
    records "$dir/BUILD_RECIPE" "$BUILD_RECIPE" &&
    records "$dir/ARCH" "$ARCH" &&
    records "$dir/SDK" "$SDK" &&
    [ -s "$dir/include/ghostty.h" ] &&
    [ -s "$dir/lib/libghostty.a" ] &&
    [ -f "$dir/resources/ghostty/shell-integration/zsh/ghostty-integration" ] &&
    [ -f "$dir/resources/terminfo/78/xterm-ghostty" ] &&
    is_verified_library "$dir/lib/libghostty.a"
}

# Clones on APFS, copies elsewhere. The destination must not exist.
copy_dir() {
  cp -cR "$1" "$2" 2>/dev/null && return 0
  rm -rf "$2"
  cp -R "$1" "$2"
}

# Swaps the prebuilt library into the worktree, or removes it when it does not
# validate. Needs CACHE_LOCK. Callers test the result, which turns `set -e` off
# in here, so every step that can fail says so.
install_from_prebuilt() {
  [ -d "$PREBUILT_DIR" ] || return 1
  mkdir -p "$(dirname "$VENDOR_DIR")" || fail "cannot create $(dirname "$VENDOR_DIR")"
  rm -rf "$VENDOR_TMP"
  copy_dir "$PREBUILT_DIR" "$VENDOR_TMP" || fail "cannot copy libghostty from $PREBUILT_DIR"
  if ! is_valid_staged_dir "$VENDOR_TMP"; then
    echo "Discarding damaged prebuilt libghostty: $PREBUILT_DIR" >&2
    rm -rf "$VENDOR_TMP" "$PREBUILT_DIR"
    return 1
  fi
  # Git tracks these two beside the generated files.
  for tracked in .gitignore README.md; do
    if [ -f "$VENDOR_DIR/$tracked" ]; then
      cp -p "$VENDOR_DIR/$tracked" "$VENDOR_TMP/$tracked" || fail "cannot keep $VENDOR_DIR/$tracked"
    fi
  done
  # A clone keeps the cached file's old time, which Cargo would read as unchanged.
  touch "$VENDOR_TMP/REVISION" "$VENDOR_TMP/lib/libghostty.a" || fail "cannot update $VENDOR_TMP"
  if [ -e "$VENDOR_DIR" ]; then
    mv "$VENDOR_DIR" "$VENDOR_OLD" || fail "cannot replace $VENDOR_DIR"
  fi
  mv "$VENDOR_TMP" "$VENDOR_DIR" || fail "cannot stage $VENDOR_DIR"
  rm -rf "$VENDOR_OLD"
}

# --- Preparation ------------------------------------------------------------

if is_valid_staged_dir "$VENDOR_DIR"; then
  echo "Prepared libghostty $GHOSTTY_TAG ($GHOSTTY_REVISION) is current"
  exit 0
fi

finish_from_prebuilt() {
  if install_from_prebuilt; then
    echo "Prepared libghostty $GHOSTTY_TAG ($GHOSTTY_REVISION) from prebuilt cache"
    exit 0
  fi
}

acquire_lock "$CACHE_LOCK"
finish_from_prebuilt
release_lock "$CACHE_LOCK"

xcrun --find metal >/dev/null 2>&1 ||
  fail "building libghostty requires Xcode with the Metal compiler"

acquire_lock "$BUILD_LOCK"
acquire_lock "$CACHE_LOCK"
# Another worktree may have built this recipe while this one waited.
finish_from_prebuilt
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
