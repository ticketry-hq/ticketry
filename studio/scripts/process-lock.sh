# Directory locks for shell scripts, taken over when their owner is gone.
#
# Sourced, not run. The sourcing script defines `fail MESSAGE` and calls
# `release_lock` for each of its locks when it exits.
#
# `mkdir` decides who takes a lock. LOCK/owner then names the process by PID
# and start time, since a PID alone is reused. LOCK.break is a lock of the same
# kind, held by the one process that is removing an abandoned LOCK.

LOCK_TIMEOUT_SECONDS=3600
# An owner names itself right after `mkdir`. A lock still unnamed after this
# long belongs to a process that died in between.
UNNAMED_LOCK_SECONDS=10

# Prints nothing when the process does not exist. The fixed time zone and
# locale make every caller read the same text.
process_start() {
  TZ=UTC0 LC_ALL=C ps -p "$1" -o lstart= 2>/dev/null | awk '{ $1 = $1; print }'
}

LOCK_OWNER="$$ $(process_start "$$")"
# Without a start time every other owner would look dead.
[ "$LOCK_OWNER" != "$$ " ] || fail "cannot read process start times with ps"

is_running() {
  [ "$(process_start "${1%% *}")" = "${1#* }" ]
}

lock_inode() {
  stat -f %i "$1" 2>/dev/null
}

# Usage: owns_lock LOCK
owns_lock() {
  [ "$(cat "$1/owner" 2>/dev/null)" = "$LOCK_OWNER" ]
}

# Succeeds when this process now holds LOCK. Never waits.
take_lock() {
  mkdir "$1" 2>/dev/null || return 1
  # A process that stalled here may have lost its directory to another one.
  # `set -C` refuses to replace the name that one has written.
  (set -C; printf '%s\n' "$LOCK_OWNER" > "$1/owner") 2>/dev/null || return 1
  owns_lock "$1"
}

# Does nothing unless this process holds LOCK.
release_lock() {
  if owns_lock "$1"; then rm -rf "$1"; fi
}

# Prints the inode of LOCK when its owner is gone, and fails otherwise.
abandoned_lock_inode() {
  # Word splitting is intended: inode, then modification time.
  # shellcheck disable=SC2046
  set -- "$1" $(stat -f '%i %m' "$1" 2>/dev/null)
  [ "$#" -eq 3 ] || return 1
  owner=$(cat "$1/owner" 2>/dev/null) || owner=""
  if [ -n "$owner" ]; then
    if is_running "$owner"; then return 1; fi
  else
    [ $(($(date +%s) - $3)) -ge "$UNNAMED_LOCK_SECONDS" ] || return 1
  fi
  printf '%s\n' "$2"
}

# Succeeds when it removed LOCK. A different inode means another process has
# taken LOCK since it was judged.
remove_abandoned_lock() {
  inode=$(abandoned_lock_inode "$1") || return 1
  [ "$(lock_inode "$1")" = "$inode" ] || return 1
  rm -rf "$1"
}

# Succeeds when LOCK is worth trying again at once.
break_abandoned_lock() {
  abandoned_lock_inode "$1" >/dev/null || return 1
  if take_lock "$1.break"; then
    # Judged again: another process may have removed it and taken LOCK.
    remove_abandoned_lock "$1" || :
    release_lock "$1.break"
    return 0
  fi
  # Another process is removing LOCK, unless it died doing so.
  remove_abandoned_lock "$1.break"
}

# Usage: acquire_lock LOCK
acquire_lock() {
  mkdir -p "$(dirname "$1")" || fail "cannot create $(dirname "$1")"
  [ -w "$(dirname "$1")" ] || fail "cannot write to $(dirname "$1")"
  waited=0
  until take_lock "$1"; do
    if break_abandoned_lock "$1"; then continue; fi
    [ "$waited" -lt "$LOCK_TIMEOUT_SECONDS" ] ||
      fail "timed out waiting for $1, held by process $(cat "$1/owner" 2>/dev/null || echo unknown)"
    if [ "$waited" -eq 0 ]; then echo "Waiting for another process ($1)"; fi
    waited=$((waited + 1))
    sleep 1
  done
}
