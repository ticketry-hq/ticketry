# Phase 5: one live download of the pinned release

2026-12-08 12:21 IST. One `curl -fL --proto '=https' --proto-redir '=https'` of
`config/t3-pin.json`'s `asset.url` into a scratch folder. Nothing from the archive
was executed or unpacked to disk; `t3-pin-inspect` (survey mode, writes nothing)
read it with the installer's own entry policy and digest.

| Fact | Pin | Live |
| --- | --- | --- |
| HTTP | — | 200 after 1 redirect, to `release-assets.githubusercontent.com` (https) |
| bytes | 150171916 | 150171916 |
| sha256 | 3c81a83f…260ab | 3c81a83f…260ab (shasum -a 256 agrees) |
| root | t3-0.1.14-darwin-arm64 | same |
| files / directories | 3169 / 182 | 3169 / 182 |
| tree bytes | 406808725 | 406808725 |
| tree digest | 4033d3db…53e1 | 4033d3db…53e1 |
| executableSha256 | 1c344545…09f5 | 1c344545…09f5 |

Result: the URL and every pinned fact match the published release.
