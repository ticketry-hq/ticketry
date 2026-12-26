from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import subprocess
import tempfile
import threading
import unittest
from unittest.mock import Mock, patch

import coordinator
import snapshot

BASE = dict(job='build', edition='both', base='a' * 40, tree='', patch='')


class CoordinatorTest(unittest.TestCase):
    def test_protocol_rejects_unknown_commands_and_bad_inputs(self):
        with patch.dict(os.environ, SSH_ORIGINAL_COMMAND='whoami'), self.assertRaises(ValueError):
            coordinator.serve({'env_id': 'test'})
        for changes in [dict(job='task'), dict(edition='dev'), dict(base='main'),
                        dict(patch='no tree'), dict(command='ls'), dict(tree='b' * 40),
                        dict(job='features', selector='project; ls'),
                        dict(job='e2e', selector='e2e/../other.spec.ts')]:
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                coordinator.validate(dict(BASE, **changes))
        request = dict(BASE, job='features', selector='a,b-1')
        coordinator.validate(request)
        self.assertIn('test:e2e:features a,b-1', coordinator.prompt(request, 'marker'))

    def test_editions_preserve_flags_and_test_configs(self):
        steps = coordinator.build_steps(BASE)
        self.assertEqual(len(steps), 4)
        self.assertNotIn('edition-core', steps[1])
        self.assertIn('--features edition-core', steps[3])
        self.assertEqual(coordinator.build_steps(dict(BASE, job='test')), [
            'TICKETRY_EDITION=pocock bun run --cwd studio test:pocock',
            'TICKETRY_EDITION=core bun run --cwd studio test'])

    def test_requires_final_confirmation_and_uses_stdin(self):
        request = dict(BASE, tree='c' * 40, patch='private change')
        with patch.object(coordinator.secrets, 'token_hex', return_value='fixed'):
            for status, output, expected in [(0, 'OK', False), (0, 'TICKETRY_PASS_fixed\nfailed', False),
                                             (1, 'TICKETRY_PASS_fixed', False), (0, 'TICKETRY_PASS_fixed', True)]:
                with patch.object(subprocess, 'run', return_value=Mock(returncode=status, stdout=output)) as run:
                    self.assertEqual(coordinator.launch(request, 'example')[0], expected)
                    self.assertIn(request['patch'], run.call_args.kwargs['input'])
                    self.assertNotIn(request['patch'], str(run.call_args.args))

    def test_join_identical_jobs_and_isolate_results(self):
        started, release = threading.Event(), threading.Event()

        def execute(request, env):
            started.set()
            self.assertTrue(release.wait(5))
            return True, 'built'

        launch = Mock(side_effect=execute)
        with tempfile.TemporaryDirectory() as tmp, ThreadPoolExecutor(2) as pool:
            cache = Path(tmp)
            first = pool.submit(coordinator.run, BASE, 'env', cache, launch)
            self.assertTrue(started.wait(5))
            second = pool.submit(coordinator.run, BASE, 'env', cache, launch)
            release.set()
            self.assertEqual(first.result(), second.result())
            self.assertEqual(launch.call_count, 1)
            for changes in [dict(edition='core'), dict(tree='b' * 40, patch='edit'),
                            dict(job='features', selector='a'), dict(job='features', selector='b')]:
                coordinator.run(dict(BASE, **changes), 'env', cache, launch)
            coordinator.run(BASE, 'other', cache, launch)
            self.assertEqual(launch.call_count, 6)


class SnapshotTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.addCleanup(os.chdir, os.getcwd())
        os.chdir(tmp.name)
        snapshot.git('init', '-q')
        snapshot.git('remote', 'add', 'origin', snapshot.REMOTE)
        Path('tracked').write_text('first\n')
        snapshot.git('add', 'tracked')
        snapshot.git('-c', 'user.name=Test', '-c', 'user.email=test@example.invalid',
                     '-c', 'commit.gpgsign=false', 'commit', '-qm', 'base')
        self.head = snapshot.git('rev-parse', 'HEAD')
        # Stand in for GitHub using a local bare remote.
        remote = tempfile.TemporaryDirectory()
        self.addCleanup(remote.cleanup)
        snapshot.git('clone', '-q', '--bare', '.', remote.name)
        mock = patch.object(snapshot, 'REMOTE', remote.name)
        mock.start()
        self.addCleanup(mock.stop)

    def test_captured_worktree_includes_new_staged_files_and_preserves_index(self):
        self.assertEqual(snapshot.snapshot(), dict(base=self.head, tree='', patch=''))
        Path('new').write_text('added\n')
        with self.assertRaisesRegex(ValueError, 'Untracked'):
            snapshot.snapshot()
        snapshot.git('add', 'new')
        index = snapshot.git('write-tree')
        Path('tracked').write_text('edit\n')
        result = snapshot.snapshot()
        self.assertIn('+edit', result['patch'])
        self.assertIn('+added', result['patch'])
        self.assertEqual(snapshot.git('write-tree'), index)
        self.assertEqual(snapshot.git('rev-parse', 'HEAD'), self.head)
        self.assertEqual(result['tree'], snapshot.working_tree())

    def test_reject_secret_binary_and_large_changes(self):
        for change in ['password = "example-password"', 'x' * snapshot.MAX_PATCH, 'a\0b']:
            Path('tracked').write_text(change)
            with self.assertRaises(ValueError):
                snapshot.snapshot()
        Path('.env').write_text('test')
        snapshot.git('add', '-f', '.env')
        with self.assertRaisesRegex(ValueError, 'Sensitive'):
            snapshot.snapshot()
