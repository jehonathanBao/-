import json
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import rust_build_cache as cache


class FakeDocker:
    def __init__(self, volumes=None):
        self.volumes = dict(volumes or {})
        self.calls = []

    def __call__(self, args):
        self.calls.append(args)
        if args[:3] == ['docker', 'volume', 'ls']:
            value = '\n'.join(self.volumes)
        elif args[:3] == ['docker', 'volume', 'create']:
            labels = dict(args[i + 1].split('=', 1) for i, arg in enumerate(args) if arg == '--label')
            self.volumes.setdefault(args[-1], labels)
            value = args[-1]
        elif args[:3] == ['docker', 'volume', 'inspect']:
            name = args[-1]
            value = json.dumps([{'Name': name, 'Driver': 'local', 'Labels': self.volumes[name], 'Options': None}])
        else:
            raise AssertionError(args)
        return value.encode()


class CacheTests(unittest.TestCase):
    def identity(self, **changes):
        fields = dict(builder='sha256:' + 'a' * 64, cargo_toml_sha256='b' * 64,
                      cargo_lock_sha256='c' * 64, target='x86_64-unknown-linux-gnu',
                      incremental='0', test_debug='0', dev_debug='0')
        return cache.CacheIdentity(**dict(fields, **changes))

    def test_target_cache_is_keyed_by_builder_dependencies_target_and_profile(self):
        original = self.identity().volume_name
        for field, value in [('builder', 'sha256:' + 'd' * 64), ('cargo_lock_sha256', 'e' * 64),
                             ('cargo_toml_sha256', 'f' * 64), ('target', 'aarch64-unknown-linux-gnu'),
                             ('incremental', '1'), ('test_debug', '1'), ('dev_debug', '1')]:
            with self.subTest(field=field):
                self.assertNotEqual(original, self.identity(**{field: value}).volume_name)

    def test_create_then_reuse_verifies_labels_and_does_not_recreate(self):
        identity = self.identity()
        docker = FakeDocker()
        self.assertEqual(cache.ensure_volume(docker, identity), identity.volume_name)
        self.assertEqual(cache.ensure_volume(docker, identity), identity.volume_name)
        self.assertEqual(sum(args[:3] == ['docker', 'volume', 'create'] for args in docker.calls), 3)
        self.assertFalse(any('rm' in args or 'prune' in args for args in docker.calls))

    def test_foreign_volume_is_rejected_without_deletion_or_label_overwrite(self):
        identity = self.identity()
        docker = FakeDocker({identity.volume_name: {'unrelated': 'owner'}})
        with self.assertRaisesRegex(ValueError, 'cache_volume_identity_mismatch'):
            cache.ensure_volume(docker, identity)
        self.assertFalse(any(args[:3] == ['docker', 'volume', 'create'] for args in docker.calls))

    def test_cache_mount_preserves_all_other_isolation_and_cargo_flags(self):
        identity = self.identity()
        original = ['docker', 'run', '--rm', '--network', 'none', '--cpus', '1.5',
                    '--memory', '4500m', '--env', 'CARGO_INCREMENTAL=0',
                    '--env', 'CARGO_PROFILE_TEST_DEBUG=0', '--env', 'CARGO_PROFILE_DEV_DEBUG=0',
                    '--entrypoint', '/bin/sh', '--workdir', '/app', identity.builder,
                    '/release/compile.sh']
        before = list(original)
        attached = cache.attach(original, identity)
        self.assertEqual(original, before)
        self.assertIn('type=volume,src=' + identity.volume_name + ',dst=/app/target', attached)
        self.assertEqual(attached[attached.index('--entrypoint') + 1], '/usr/bin/flock')
        self.assertEqual(attached[-4:], ['-n', '/build-lease/compile.lock', '/bin/sh', '/release/compile.sh'])
        self.assertIn('type=volume,src=' + identity.volume_name + '-lease,dst=/build-lease', attached)
        self.assertIn('type=volume,src=' + identity.volume_name + '-workspace,dst=/app,volume-nocopy', attached)
        self.assertFalse(attached[-3].startswith('/app/target/'), 'cargo clean must never remove the lock inode')
        for expected in ('CARGO_INCREMENTAL=0', 'none', '1.5', '4500m'):
            self.assertIn(expected, attached)

    def test_mismatched_profile_existing_target_mount_or_non_shell_payload_rejects(self):
        identity = self.identity()
        good = ['docker', 'run', '--env', 'CARGO_INCREMENTAL=0', '--env', 'CARGO_PROFILE_TEST_DEBUG=0',
                '--env', 'CARGO_PROFILE_DEV_DEBUG=0', '--entrypoint', '/bin/sh', '--workdir', '/app',
                identity.builder, '/release/compile.sh']
        variants = [good[:-2] + ['sha256:' + 'e' * 64, good[-1]],
                    [x.replace('CARGO_INCREMENTAL=0', 'CARGO_INCREMENTAL=1') for x in good],
                    good[:2] + ['--mount', 'type=bind,src=/x,dst=/app/target'] + good[2:],
                    good[:-1] + ['-c', 'arbitrary shell'],
                    [x.replace('/bin/sh', '/bin/bash') for x in good]]
        for command in variants:
            with self.subTest(command=command), self.assertRaises(ValueError):
                cache.attach(command, identity)

    def test_input_validation_rejects_unpinned_or_path_like_inputs(self):
        for fields in ({'builder': 'rust:latest'}, {'target': '../other'},
                       {'cargo_lock_sha256': 'not-a-hash'}, {'incremental': 'yes'}):
            with self.subTest(fields=fields), self.assertRaises(ValueError):
                self.identity(**fields)

    def test_source_revision_survives_release_script_and_integration_test_only_changes(self):
        files = {'Cargo.toml': 'a' * 64, 'Cargo.lock': 'b' * 64, 'src/lib.rs': 'c' * 64,
                 'src/main.rs': 'd' * 64, 'web/index.html': 'e' * 64,
                 'compile.sh': 'f' * 64, 'tests/example.rs': '1' * 64}
        first = cache.source_revision(files)
        self.assertEqual(len(first), 64)
        self.assertEqual(first, cache.source_revision(dict(reversed(list(files.items())))))
        files['compile.sh'] = '2' * 64
        files['tests/example.rs'] = '3' * 64
        self.assertEqual(first, cache.source_revision(files))
        for name in ('Cargo.lock', 'src/main.rs', 'web/index.html'):
            changed = dict(files, **{name: '4' * 64})
            self.assertNotEqual(first, cache.source_revision(changed))

    def test_source_revision_rejects_incomplete_private_or_unknown_inputs(self):
        files = {'Cargo.toml': 'a' * 64, 'Cargo.lock': 'b' * 64, 'src/lib.rs': 'c' * 64, 'src/main.rs': 'd' * 64}
        variants = [dict(files, **{'secrets/key': 'e' * 64}), dict(files, **{'src/../other': 'e' * 64}),
                    dict(files, **{'src/.env': 'e' * 64}), dict(files, **{'Cargo.lock': 'bad'})]
        variants.append({name: value for name, value in files.items() if name != 'Cargo.lock'})
        for value in variants:
            with self.subTest(value=value), self.assertRaises(ValueError):
                cache.source_revision(value)


if __name__ == '__main__':
    unittest.main()
