"""Build inputs. Never move HEAD, update the working index or publish a ref."""
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

REMOTE = 'https://github.com/ticketry-hq/ticketry.git'
MAX_PATCH = 24000
OID = re.compile('[0-9a-f]{40}')
SENSITIVE = re.compile(r'(^|/)(\.env($|\.)|\.ssh/|\.npmrc$|\.netrc$|credentials(\.|$)|id_(rsa|ed25519)|.*\.(key|pem|p12|pfx|sqlite3?|db)$)', re.I)
TOKEN = re.compile(r'-----BEGIN [A-Z ]*PRIVATE KEY-----|(?:gh[pousr]_|github_pat_|sk-|AKIA|xox[baprs]-)[A-Za-z0-9_-]{16,}|(?:password|token|api[_-]?key|secret)\s*[:=]\s*[\x27"][^\x27"\s]{8,}', re.I)


def git(*args, env=None):
    return subprocess.check_output(['git', *args], env=env).decode('utf-8').rstrip('\n')


def remote_tip(branch):
    if not re.fullmatch(r'[a-zA-Z0-9_][a-zA-Z0-9_./-]*', branch):
        raise ValueError('Invalid branch')
    git('check-ref-format', 'refs/heads/' + branch)
    return git('ls-remote', '--exit-code', REMOTE, 'refs/heads/' + branch).split()[0]


def validate_patch(patch):
    if len(patch.encode()) > MAX_PATCH or 'GIT binary patch' in patch or '\x00' in patch:
        raise ValueError('Binary or large patch. Use a reviewed, pushed branch or run explicitly locally.')
    if TOKEN.search(patch) or any(SENSITIVE.search(line) for line in patch.splitlines()
                                  if line.startswith(('+++ b/', '--- a/'))):
        raise ValueError('Possible secret in patch. No upload. Review or run explicitly locally.')


def working_tree():
    untracked = git('ls-files', '-z', '--others', '--exclude-standard')
    if untracked:
        raise ValueError('Untracked files need review. Stage intended files or ignore unrelated files: '
                         + ', '.join(untracked.strip('\0').split('\0')[:4]))
    if git('ls-files', '-u'):
        raise ValueError('Resolve index conflicts before building.')
    with tempfile.TemporaryDirectory() as directory:
        index = Path(directory) / 'index'
        shutil.copyfile(git('rev-parse', '--git-path', 'index'), index)
        env = dict(os.environ, GIT_INDEX_FILE=str(index))
        git('add', '-u', '--', '.', env=env)
        return git('write-tree', env=env)


def snapshot(branch=None):
    if branch:
        sha = remote_tip(branch)
        return dict(base=sha, tree='', patch='')
    root = git('rev-parse', '--show-toplevel')
    os.chdir(root)
    remotes = [git('remote', 'get-url', name) for name in git('remote').splitlines()]
    if not any(re.fullmatch(r'(?:https://github.com/|git@github.com:)(?:ticketry-hq|charleeagni)/ticketry(?:\.git)?', r) for r in remotes):
        raise ValueError('Run in a Ticketry checkout or specify a pushed branch.')
    tree = working_tree()
    head = git('rev-parse', 'HEAD')
    tips = {line.split()[0] for line in git('ls-remote', '--heads', REMOTE).splitlines()}
    if head in tips:
        base = head
    else:
        main = remote_tip('main')
        if subprocess.call(['git', 'cat-file', '-e', main], stderr=subprocess.DEVNULL):
            git('fetch', '--no-tags', '--no-write-fetch-head', REMOTE, main)
        base = git('merge-base', main, head)
    if tree == git('rev-parse', base + '^{tree}'):
        return dict(base=base, tree='', patch='')
    paths = git('diff', '--name-only', '-z', '--no-renames', base, tree).split('\0')
    if any(SENSITIVE.search(p) for p in paths):
        raise ValueError('Sensitive filename in snapshot. No upload.')
    patch = subprocess.check_output(['git', 'diff', '--binary', '--no-ext-diff', '--no-textconv',
                                     '--no-color', '--no-renames', '--src-prefix=a/', '--dst-prefix=b/',
                                     base, tree]).decode('utf-8')
    validate_patch(patch)
    return dict(base=base, tree=tree, patch=patch)
