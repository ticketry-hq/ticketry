#!/bin/sh
set -eu

SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
STUDIO_DIR=$(CDPATH= cd -- "$SCRIPT_DIR/.." && pwd)
TEST_DIR=$(mktemp -d "${TMPDIR:-/tmp}/ticketry-native-agent-chat-view-frame.XXXXXX")
trap 'rm -rf "$TEST_DIR"' EXIT

clang \
  -fobjc-arc \
  -Wall \
  -Wextra \
  -Werror \
  -framework AppKit \
  -framework WebKit \
  "$STUDIO_DIR/src-tauri/native/tests/agent_chat_view_frame_tests.m" \
  -o "$TEST_DIR/agent_chat_view_frame_tests"

"$TEST_DIR/agent_chat_view_frame_tests"
