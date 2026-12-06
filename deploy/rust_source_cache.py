"""Synchronize verified public sources inside an exclusively leased build volume.

The caller holds the separate cache lease. Never use on a user's checkout or a
live application directory. Unknown files and changed stale files fail closed.
"""
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import time
import uuid

SCOPES = {'src', 'tests', 'config', 'web', 'fixtures', 'docs'}
ROOT_FILES = {'Cargo.toml', 'Cargo.lock', 'build.rs'}


def _name(name: str) -> str:
    parts = PurePosixPath(name).parts
    if not parts or '\\' in name or name.startswith('/') or any(part in ('', '.', '..') or part.startswith('.') for part in name.split('/')):
        raise ValueError('source_cache_path_invalid')
    if name not in ROOT_FILES and (len(parts) < 2 or parts[0] not in SCOPES):
        raise ValueError('source_cache_scope_invalid')
    return name


def _path(root: Path, name: str) -> Path:
    parts = PurePosixPath(_name(name)).parts
    for i in range(len(parts) + 1):
        if root.joinpath(*parts[:i]).is_symlink():
            raise ValueError('source_cache_symlink')
    path = root.joinpath(*parts)
    if not path.resolve().is_relative_to(root.resolve()):
        raise ValueError('source_cache_path_escape')
    return path


def sync_sources(workspace: Path, state_file: Path, inputs: dict[str, tuple[Path, str]]) -> dict[str, int]:
    if workspace.is_symlink() or state_file.is_symlink() or state_file.resolve().is_relative_to(workspace.resolve()):
        raise ValueError('source_cache_ownership_invalid')
    workspace.mkdir(parents=True, exist_ok=True)
    incoming = {}
    total = 0
    for name, (source, expected) in inputs.items():
        _path(workspace, name)
        if not re.fullmatch('[a-f0-9]{64}', expected) or source.is_symlink() or not source.is_file():
            raise ValueError('source_cache_input_invalid')
        data = source.read_bytes()
        total += len(data)
        if total > 256 * 1024**2 or hashlib.sha256(data).hexdigest() != expected:
            raise ValueError('source_cache_input_hash_invalid')
        incoming[name] = (data, expected)
    old = {}
    if state_file.exists():
        if state_file.stat().st_size > 4 * 1024**2:
            raise ValueError('source_cache_state_oversized')
        state = json.loads(state_file.read_bytes())
        if state.get('protocol') != 1 or not isinstance(state.get('files'), dict):
            raise ValueError('source_cache_state_invalid')
        old = state['files']
        for name, expected in old.items():
            _path(workspace, name)
            if not isinstance(expected, str) or not re.fullmatch('[a-f0-9]{64}', expected):
                raise ValueError('source_cache_state_invalid')
    actual = {}
    for child in workspace.iterdir():
        if child.name not in SCOPES | ROOT_FILES | {'target'} or child.is_symlink():
            raise ValueError('source_cache_untracked_root')
        if child.name == 'target':
            continue
        paths = child.rglob('*') if child.is_dir() else [child]
        for path in paths:
            name = path.relative_to(workspace).as_posix()
            _path(workspace, name)
            if path.is_file():
                actual[name] = hashlib.sha256(path.read_bytes()).hexdigest()
            elif not path.is_dir():
                raise ValueError('source_cache_non_regular_source')
    stale = set(actual) - set(incoming)
    for name in stale:
        if name not in old:
            raise ValueError('source_cache_untracked_source')
        if actual[name] != old[name]:
            raise ValueError('source_cache_stale_source_modified')
    changed = {name for name, (_, expected) in incoming.items() if actual.get(name) != expected}
    if changed or stale:
        now = time.time_ns()
        if any(path.stat().st_mtime_ns >= now for path in (workspace / 'target').rglob('invoked.timestamp')):
            raise ValueError('source_cache_clock_regressed')
    # All authority/hash/path checks precede changes. Only unchanged, previously
    # tracked public sources may be removed; arbitrary cache files are preserved.
    for name in stale:
        _path(workspace, name).unlink()
    for name in changed:
        path = _path(workspace, name)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(incoming[name][0])  # fresh mtime even if input had an old one
    state_file.parent.mkdir(parents=True, exist_ok=True)
    temporary = state_file.with_name(state_file.name + '.' + uuid.uuid4().hex + '.tmp')
    try:
        with temporary.open('x') as stream:
            json.dump({'protocol': 1, 'files': {name: expected for name, (_, expected) in incoming.items()}}, stream, sort_keys=True)
        os.replace(temporary, state_file)
    finally:
        if temporary.exists():
            temporary.unlink()
    return {'changed': len(changed), 'removed': len(stale), 'kept': len(incoming) - len(changed)}
