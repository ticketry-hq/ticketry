# libghostty build output

Run `bun run libghostty:prepare` from `studio/` before building the
macOS native-terminal spike. The script checks out Ghostty v1.3.1 at
`332b2aefc6e72d363aa93ab6ecfc86eeeeb5ed28`, applies the committed
native-static build patch, and writes `include/ghostty.h`, `lib/libghostty.a`,
and `REVISION` here. `BUILD_RECIPE` fingerprints the preparation script and
patch, and `ARCH` and `SDK` name the machine and the macOS SDK and Xcode it was
built with. A change to any of them invalidates an existing library.

Finished libraries are kept in `~/.cache/ticketry/libghostty/prebuilt`
(`MUXED_LIBGHOSTTY_CACHE_DIR` moves the cache), so another worktree restores one
instead of building it.

Build with `-Dsentry=false`. Ticketry collects macOS crash reports; Ghostty's
embedded handler would intercept native faults and prevent those reports.
Preparation rejects a library containing Sentry or Breakpad handler symbols, one
that lacks a function the native host calls, and any library it cannot check.

Generated library artifacts are intentionally ignored.
