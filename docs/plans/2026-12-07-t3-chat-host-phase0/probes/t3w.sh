#!/bin/zsh
# Guarded t3 wrapper: always uses the scratch home, refuses the real ~/.t3.
export T3CODE_HOME="/private/tmp/claude-501/-Users-karthik-merge-conflicts-ticketry-main/2cdaed5b-584c-49c6-9486-7e97d283e716/scratchpad/home"
real=$(cd "$T3CODE_HOME" && pwd -P)
[[ "$real" == "$(cd ~ && pwd -P)/.t3"* ]] && { echo "refusing: T3CODE_HOME is the real ~/.t3" >&2; exit 97; }
exec "/private/tmp/claude-501/-Users-karthik-merge-conflicts-ticketry-main/2cdaed5b-584c-49c6-9486-7e97d283e716/scratchpad/bin/t3-0.1.14-darwin-arm64/t3" "$@"
