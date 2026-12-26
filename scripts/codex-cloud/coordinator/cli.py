import argparse
import json
import os
import subprocess
import sys

from coordinator import CONFIG, EDITIONS, JOBS, dispatch, serve, validate
from snapshot import snapshot


def main():
    os.umask(0o077)
    if sys.argv[1:] == ['--serve']:
        return serve(json.loads((CONFIG / 'config.json').read_text()))
    parser = argparse.ArgumentParser(description='Run an isolated Ticketry build in Codex Cloud.')
    parser.add_argument('job', choices=[*JOBS, 'task'], nargs='?', default='build')
    parser.add_argument('ref', nargs='?', help='Pushed branch or . for local tracked snapshot (default). For task: instructions.')
    parser.add_argument('edition', nargs='?', help='both (default), core or pocock. For task: pushed branch.')
    parser.add_argument('--selector', help='Feature IDs separated by commas or one e2e/...spec.ts path')
    parser.add_argument('--dry-run', action='store_true', help='Check snapshot without submitting to Codex')
    args = parser.parse_args()
    if args.job == 'task':
        if not args.ref:
            parser.error('Specify task instructions')
        legacy = CONFIG / 'task'
        if not legacy.is_file() or args.dry_run:
            parser.error('Custom tasks are only available on the build host via the original launcher.')
        os.execv(legacy, [str(legacy), 'task', args.ref, args.edition or 'main'])
    edition = args.edition or os.getenv('TICKETRY_EDITION', 'both')
    if edition not in EDITIONS:
        parser.error('Choose core, pocock or both')
    branch = None if args.ref in (None, '.') else args.ref
    if args.ref is None and subprocess.call(['git', 'rev-parse', '--show-toplevel'],
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL):
        branch = 'main'
    request = dict(job=args.job, edition=edition, **snapshot(branch))
    if args.selector is not None:
        request['selector'] = args.selector
    validate(request)
    if args.dry_run:
        return True, f"{args.job} {edition}, base {request['base']}, tree {request['tree'] or 'unchanged'}, {len(request['patch'].encode())} patch bytes"
    return dispatch(request, json.loads((CONFIG / 'config.json').read_text()))


if __name__ == '__main__':
    try:
        passed, message = main()
        if message:
            print(message)
        sys.exit(0 if passed else 1)
    except (OSError, ValueError, subprocess.SubprocessError) as exc:
        # Don't echo command arguments, which may contain private diffs.
        detail = type(exc).__name__ if isinstance(exc, subprocess.SubprocessError) else str(exc)
        sys.exit('ticketry-cloud: ' + detail)
