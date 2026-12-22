#!/bin/sh
# Bring this checkout and its remote branch to the same commit.
#
# Run it on each machine that works on the branch; afterwards they hold the same
# code. One run does three things, in order:
#
#   1. Checkpoint: commit every uncommitted change as a "wip: sync checkpoint".
#   2. Receive: merge the commits the remote branch has that this checkout lacks.
#   3. Send: push.
#
# It never rebases, resets, stashes or force-pushes. If both sides changed the
# same lines it aborts the merge, leaves the local checkpoint commit in place,
# and exits 2 so a person or an agent can resolve it.
#
# Usage: scripts/machine-sync.sh [--include <ignored-path>]... [--dry-run]
#
#   --include <path>  Also commit new files under a git-ignored path (for example
#                     one design directory under spec/). Tracked files are always
#                     included, ignored or not.
#   --dry-run         Report what would be committed, received and sent.
#
# Exit codes: 0 in sync, 2 merge conflict, 3 refused (see message), 1 other error.
set -eu

die() {
  echo "machine-sync: $1" >&2
  exit "${2:-1}"
}

dry_run=0
includes=""
while [ $# -gt 0 ]; do
  case "$1" in
    (--include)
      [ $# -ge 2 ] || die "--include needs a path"
      includes="$includes
$2"
      shift 2
      ;;
    (--dry-run)
      dry_run=1
      shift
      ;;
    (*) die "unknown argument: $1" ;;
  esac
done

cd "$(git rev-parse --show-toplevel)"
branch=$(git symbolic-ref --quiet --short HEAD) || die "not on a branch (detached HEAD)" 3
remote=$(git config "branch.$branch.remote") || die "branch $branch has no upstream; push it once with -u" 3
merge_ref=$(git config "branch.$branch.merge")
remote_branch=${merge_ref#refs/heads/}
upstream="$remote/$remote_branch"

git_dir=$(git rev-parse --git-dir)
for marker in MERGE_HEAD CHERRY_PICK_HEAD REVERT_HEAD rebase-merge rebase-apply; do
  [ ! -e "$git_dir/$marker" ] || die "a merge, rebase or cherry-pick is in progress; finish it first" 3
done

# New files that would be published. Refuse anything that looks like a secret or
# a large binary before touching the index.
new_files=$(
  git ls-files --others --exclude-standard
  printf '%s\n' "$includes" | while IFS= read -r path; do
    [ -n "$path" ] || continue
    git ls-files --others --ignored --exclude-standard -- "$path"
  done
)
refuse_reason() {
  case "$(basename "$1" | tr '[:upper:]' '[:lower:]')" in
    (.env | .env.* | *.pem | *.key | *.p12 | *.pfx | id_rsa* | id_ed25519* | *credential* | *secret*)
      echo "looks like a secret"
      return
      ;;
  esac
  if [ -f "$1" ] && [ "$(wc -c < "$1")" -gt 5242880 ]; then
    echo "larger than 5 MB"
  fi
}
refused=$(
  printf '%s\n' "$new_files" | while IFS= read -r file; do
    [ -n "$file" ] || continue
    reason=$(refuse_reason "$file")
    [ -z "$reason" ] || echo "  $file ($reason)"
  done
)
if [ -n "$refused" ]; then
  echo "machine-sync: refusing to commit these new files; ignore or remove them, then run again:" >&2
  echo "$refused" >&2
  exit 3
fi

before=$(git rev-parse HEAD)
dirty=$(git status --porcelain | wc -l | tr -d ' ')
included_new=$(printf '%s\n' "$new_files" | grep -c . || true)

if [ "$dry_run" -eq 1 ]; then
  git fetch --quiet "$remote" "$remote_branch"
  echo "machine-sync (dry run) on $branch"
  echo "  would checkpoint: $dirty changed paths ($included_new new files)"
  echo "  would receive:    $(git rev-list --count "HEAD..$upstream") commits"
  echo "  would send:       $(git rev-list --count "$upstream..HEAD") commits, plus the checkpoint"
  exit 0
fi

# 1. Checkpoint.
checkpoint="none"
git add -A
printf '%s\n' "$includes" | while IFS= read -r path; do
  [ -n "$path" ] || continue
  [ ! -e "$path" ] || git add -f -- "$path"
done
if ! git diff --cached --quiet; then
  files=$(git diff --cached --name-only | wc -l | tr -d ' ')
  git commit --quiet \
    -m "wip: sync checkpoint ($(date -u +%Y-%m-%dT%H:%MZ))" \
    -m "Unreviewed snapshot of work in progress, taken by scripts/machine-sync.sh to bring another machine to the same code. It may not build or pass tests."
  checkpoint="$(git rev-parse --short HEAD) ($files files)"
fi

# 2. Receive.
git fetch --quiet "$remote" "$remote_branch"
behind=$(git rev-list --count "HEAD..$upstream")
if [ "$behind" -gt 0 ]; then
  if ! git merge --quiet --no-edit "$upstream"; then
    conflicts=$(git diff --name-only --diff-filter=U)
    git merge --abort
    echo "machine-sync: CONFLICT. Both machines changed the same lines in:" >&2
    echo "$conflicts" | sed 's/^/  /' >&2
    echo "machine-sync: the merge was aborted and nothing was pushed. Local checkpoint: $checkpoint" >&2
    exit 2
  fi
fi

# 3. Send.
ahead=$(git rev-list --count "$upstream..HEAD")
if [ "$ahead" -gt 0 ]; then
  git push --quiet "$remote" "HEAD:refs/heads/$remote_branch"
fi

after=$(git rev-parse HEAD)
echo "machine-sync on $branch"
echo "  checkpoint: $checkpoint"
echo "  received:   $behind commits"
echo "  sent:       $ahead commits"
echo "  head:       $(git rev-parse --short "$before") -> $(git rev-parse --short "$after")"

# Tell the caller what kind of follow-up the received changes need.
if [ "$before" != "$after" ]; then
  changed=$(git diff --name-only "$before" "$after")
  needs=""
  echo "$changed" | grep -qE '(^|/)(bun\.lock|package\.json)$' && needs="$needs install"
  echo "$changed" | grep -qE '^studio/src-tauri/|(^|/)Cargo\.(toml|lock)$' && needs="$needs rebuild"
  echo "$changed" | grep -qE '^studio/src/' && needs="$needs frontend"
  echo "  changed:   ${needs:- docs-or-other-only}"
fi
