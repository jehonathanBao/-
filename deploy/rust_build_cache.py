"""Owned Cargo target cache for an already verified, isolated build command.

No deployment, build, cache deletion, artifact shortcut or profile change occurs
on import. The caller retains source verification, disk/resource preflight,
payload timeout, exact-container cleanup, tests and binary identity checks.
"""

from dataclasses import asdict, dataclass
import hashlib
import json
import re
from typing import Callable

DockerCommand = Callable[[list[str]], bytes]
PROTOCOL = 'toxic-rust-target-v1'


def source_revision(files: dict[str, str]) -> str:
    """Fingerprint verified backend build sources, independently of task ID.

    The caller supplies approved relative paths and byte hashes, not secrets or
    file contents. Deployment attempt IDs remain in the release manifest/image
    labels. This value may be passed to the existing BUILD_GIT_SHA input; health
    verification must then expect this exact fingerprint, not the attempt ID.
    """
    selected = {}
    generated = {'compile.sh', 'verify-source-tree.sh', 'expected-source-sha256.txt', 'test-runner.sh'}
    required = {'Cargo.toml', 'Cargo.lock', 'src/lib.rs', 'src/main.rs'}
    for name, digest in files.items():
        if not re.fullmatch(r'[A-Za-z0-9_./-]+', name) or name.startswith('/') or any(part in ('', '.', '..', 'target', '.git', 'node_modules') or part.startswith('.') for part in name.split('/')):
            raise ValueError('cache_source_path_invalid')
        if not re.fullmatch(r'[a-f0-9]{64}', digest):
            raise ValueError('cache_source_hash_invalid')
        if name in generated or name.startswith('tests/'):
            continue
        if name in {'Cargo.toml', 'Cargo.lock', 'build.rs'} or name.startswith(('src/', 'web/', 'config/', 'docs/', 'fixtures/')):
            selected[name] = digest
        else:
            raise ValueError('cache_source_scope_unknown')
    if not required.issubset(selected):
        raise ValueError('cache_source_inputs_incomplete')
    value = {'protocol': 'toxic-backend-source-v1', 'files': selected}
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(',', ':')).encode()).hexdigest()


@dataclass(frozen=True)
class CacheIdentity:
    builder: str
    cargo_toml_sha256: str
    cargo_lock_sha256: str
    target: str
    incremental: str
    test_debug: str
    dev_debug: str

    def __post_init__(self) -> None:
        if not re.fullmatch(r'sha256:[a-f0-9]{64}', self.builder):
            raise ValueError('cache_builder_digest_required')
        for digest in (self.cargo_toml_sha256, self.cargo_lock_sha256):
            if not re.fullmatch(r'[a-f0-9]{64}', digest):
                raise ValueError('cache_dependency_digest_required')
        if self.target not in ('x86_64-unknown-linux-gnu', 'aarch64-unknown-linux-gnu'):
            raise ValueError('cache_target_unsupported')
        if self.incremental not in ('0', '1') or self.test_debug not in ('0', '1', '2') or self.dev_debug not in ('0', '1', '2'):
            raise ValueError('cache_profile_invalid')

    @property
    def digest(self) -> str:
        value = {'protocol': PROTOCOL, **asdict(self)}
        return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(',', ':')).encode()).hexdigest()

    @property
    def volume_name(self) -> str:
        return 'toxic-rust-target-' + self.digest

    @property
    def labels(self) -> dict[str, str]:
        return {'toxic.build-cache.protocol': PROTOCOL, 'toxic.build-cache.identity': self.digest,
                'toxic.build-cache.builder': self.builder}


def ensure_volume(run: DockerCommand, identity: CacheIdentity) -> str:
    """Create only a new owned volume or validate an existing exact identity.

    Docker seeds a new target mount from the immutable builder's /app/target.
    No nocopy flag hides the existing dependency cache. Disk preflight belongs
    to the build owner; no automatic eviction is permitted here.
    """
    _ensure_named_volume(run, identity.volume_name, {**identity.labels, 'toxic.build-cache.role': 'target'})
    _ensure_named_volume(run, identity.volume_name + '-lease', {**identity.labels, 'toxic.build-cache.role': 'lease'})
    _ensure_named_volume(run, identity.volume_name + '-workspace', {**identity.labels, 'toxic.build-cache.role': 'workspace'})
    return identity.volume_name


def _ensure_named_volume(run: DockerCommand, name: str, expected_labels: dict[str, str]) -> None:
    names = run(['docker', 'volume', 'ls', '--format', '{{.Name}}']).decode().splitlines()
    if name not in names:
        command = ['docker', 'volume', 'create']
        for key, value in expected_labels.items():
            command += ['--label', key + '=' + value]
        created = run(command + [name]).decode().strip()
        if created != name:
            raise ValueError('cache_volume_create_identity_mismatch')
    data = json.loads(run(['docker', 'volume', 'inspect', name]))
    if not isinstance(data, list) or len(data) != 1:
        raise ValueError('cache_volume_identity_mismatch')
    item = data[0]
    labels = item.get('Labels') or {}
    if item.get('Name') != name or item.get('Driver') != 'local' or item.get('Options') not in (None, {}) or any(labels.get(key) != value for key, value in expected_labels.items()):
        raise ValueError('cache_volume_identity_mismatch')


def attach(command: list[str], identity: CacheIdentity) -> list[str]:
    """Add only target persistence and a nonwaiting, process-held target lease.

    Every build sharing the cache must use this entrypoint. The lock is held
    until the shell/Cargo child ends, including an orphaned live payload. A
    competing build fails immediately; it cannot corrupt or wait on the cache.
    A separate lease volume survives cargo clean/replacement of target. Reviewed
    payloads must not delete or replace /build-lease or its lock file.
    Cargo still validates all inputs. Cached binaries are never published here.
    """
    if command[:2] not in (['docker', 'run'], ['docker', 'create']) or command.count(identity.builder) != 1:
        raise ValueError('cache_build_command_unsupported')
    index = command.index(identity.builder)
    prefix, payload = list(command[:index]), command[index + 1:]
    if len(payload) != 1 or not re.fullmatch(r'/[A-Za-z0-9_./-]+\.sh', payload[0]) or '..' in payload[0].split('/'):
        raise ValueError('cache_shell_payload_required')
    if any('/app/target' in value or '/build-lease' in value or 'dst=/app,' in value or value.endswith('dst=/app') for value in prefix):
        raise ValueError('cache_target_already_configured')
    try:
        entry = prefix.index('--entrypoint')
        workdir = prefix.index('--workdir')
    except ValueError as error:
        raise ValueError('cache_entrypoint_workdir_required') from error
    if prefix.count('--entrypoint') != 1 or prefix.count('--workdir') != 1 or entry + 1 >= len(prefix) or workdir + 1 >= len(prefix) or prefix[entry + 1] != '/bin/sh' or prefix[workdir + 1] != '/app':
        raise ValueError('cache_entrypoint_workdir_unsupported')
    expected = {'CARGO_INCREMENTAL': identity.incremental, 'CARGO_PROFILE_TEST_DEBUG': identity.test_debug,
                'CARGO_PROFILE_DEV_DEBUG': identity.dev_debug}
    for key, value in expected.items():
        occurrences = [arg for arg in prefix if arg.startswith(key + '=')]
        if occurrences != [key + '=' + value]:
            raise ValueError('cache_profile_command_mismatch')
    prefix[entry + 1] = '/usr/bin/flock'
    return prefix + ['--mount', 'type=volume,src=' + identity.volume_name + '-workspace,dst=/app,volume-nocopy',
                     '--mount', 'type=volume,src=' + identity.volume_name + ',dst=/app/target',
                     '--mount', 'type=volume,src=' + identity.volume_name + '-lease,dst=/build-lease',
                     identity.builder, '-n', '/build-lease/compile.lock', '/bin/sh', payload[0]]
