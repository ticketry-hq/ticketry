"""Install outside worktrees. Host config and credentials never enter Git."""
import argparse
import json
import os
from pathlib import Path
import re
import shutil
import tempfile

home = Path.home()
config = home / '.config/ticketry-cloud'
bin_dir = home / '.local/bin'
source = Path(__file__).resolve().parent
policy = """<!-- ticketry-cloud:start -->
## Ticketry builds on these Macs
Only in Ticketry desktop checkouts (ticketry-hq/ticketry or charleeagni/ticketry),
use `~/.local/bin/ticketry-cloud build . both` for portable builds. Use the same
launcher with web, rust, typecheck, test, pocock-test, acceptance, rust-test,
graphql, e2e, features or check in place of build. Select core or pocock in
place of both for a single edition. Use the current worktree (`.`), review and
stage new source files first. Never publish a branch to run checks. On Cloud
failure report the blocker, do not retry a heavy job locally automatically.
Keep editing, focused unit tests, native desktop work, signing and packaging
on Mac. For explicitly requested local heavy work set TICKETRY_LOCAL=1.
In Linux Cloud or CI use the repo commands directly, never delegate recursively.
<!-- ticketry-cloud:end -->"""


def write(path, content, mode=0o600):
    path.parent.mkdir(parents=True, exist_ok=True)
    if path.is_symlink():
        raise ValueError(f'Refusing to replace a symlink: {path}')
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False, mode='w') as out:
        out.write(content)
        os.chmod(out.name, mode)
    os.replace(out.name, path)


def install():
    parser = argparse.ArgumentParser()
    role = parser.add_mutually_exclusive_group(required=True)
    role.add_argument('--env-id')
    role.add_argument('--host')
    args = parser.parse_args()
    os.umask(0o077)
    if args.host:
        if not re.fullmatch('[a-zA-Z0-9_.]+@[a-zA-Z0-9_.-]+', args.host):
            parser.error('Expected user@host')
        for name in ['build_ed25519', 'known_hosts']:
            if not (config / name).is_file():
                parser.error(f'Missing {config / name}')
    target = bin_dir / 'ticketry-cloud'
    if target.exists() and 'ticketry coordinator' not in target.read_text():
        if not args.env_id or 'On-demand builds of pushed Ticketry branches' not in target.read_text():
            parser.error('Refusing to replace an unrelated executable')
        config.mkdir(parents=True, exist_ok=True)
        if not (config / 'task').exists():
            shutil.copy2(target, config / 'task')
    for name in ['cli.py', 'snapshot.py', 'coordinator.py']:
        write(config / name, (source / name).read_text())
    write(config / 'config.json', json.dumps({'host': args.host} if args.host else {'env_id': args.env_id}))
    write(target, """#!/bin/sh
# ticketry coordinator
export PATH="/opt/homebrew/bin:/usr/local/bin:$PATH"
exec /usr/bin/python3 -EsB "$HOME/.config/ticketry-cloud/cli.py" "$@"
""", 0o700)
    for rel in ['.codex/AGENTS.md', '.claude/CLAUDE.md', '.claude-team/CLAUDE.md', '.gemini/GEMINI.md']:
        path = home / rel
        if not path.parent.exists():
            continue
        old = path.read_text() if path.exists() else ''
        if '<!-- ticketry-cloud:start -->' in old:
            updated = re.sub('<!-- ticketry-cloud:start -->.*?<!-- ticketry-cloud:end -->', policy, old, flags=re.S)
        else:
            updated = old + ('\n\n' if old else '') + policy + '\n'
        if old != updated:
            write(path, updated, path.stat().st_mode & 0o777 if path.exists() else 0o600)
    print(f'Installed {target}')


if __name__ == '__main__':
    install()
