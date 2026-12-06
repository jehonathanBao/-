"""Read-only point-in-time Linux database handle inventory; never an exclusivity gate."""
from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import stat
import time


def _scan_process(process: Path, targets: dict[tuple[int, int], str], deadline: float):
    rows = []
    reasons = {'deadline': 0, 'fd_unreadable_or_changed': 0}
    for fd in (process / 'fd').iterdir():
        if time.monotonic() >= deadline:
            reasons['deadline'] += 1
            return rows, reasons
        try:
            info = fd.stat()
            label = targets.get((info.st_dev, info.st_ino))
            if label is None:
                continue
            flags = (process / 'fdinfo' / fd.name).read_text().splitlines()
            line = next(x for x in flags if x.startswith('flags:'))
            mode = int(line.split()[1], 8) & os.O_ACCMODE
            access = {os.O_RDONLY: 'read_only', os.O_WRONLY: 'write_only', os.O_RDWR: 'read_write'}.get(mode)
            if access is None:
                reasons['fd_unreadable_or_changed'] += 1
                access = 'unknown'
            rows.append({'pid': int(process.name), 'file': label, 'access': access})
        except (OSError, ValueError, StopIteration, IndexError):
            # A disappearing descriptor may have been a target; stay conservative.
            reasons['fd_unreadable_or_changed'] += 1
    return rows, reasons


def audit_handles(database: Path, proc_root: Path = Path('/proc'), *, budget_seconds: float = 8.0):
    result = {'status': 'incomplete', 'exclusive_proven': False, 'handles': [],
              'scope': 'current_inodes_and_open_handles_only',
              'incomplete_reasons': {'invalid_target': 0, 'invalid_budget': 0, 'deadline': 0,
                                     'process_unreadable': 0, 'fd_unreadable_or_changed': 0,
                                     'proc_or_target_unreadable': 0}}
    if not 0 < budget_seconds <= 30:
        result['incomplete_reasons']['invalid_budget'] += 1
        return result
    try:
        database = Path(database)
        info = database.lstat()
        if not stat.S_ISREG(info.st_mode):
            result['incomplete_reasons']['invalid_target'] += 1
            return result
        targets = {(info.st_dev, info.st_ino): 'db'}
        for label, suffix in (('wal', '-wal'), ('shm', '-shm')):
            path = Path(str(database) + suffix)
            try:
                info = path.lstat()
            except FileNotFoundError:
                continue
            if not stat.S_ISREG(info.st_mode) or (info.st_dev, info.st_ino) in targets:
                result['incomplete_reasons']['invalid_target'] += 1
                return result
            targets[(info.st_dev, info.st_ino)] = label
        deadline = time.monotonic() + budget_seconds
        for process in proc_root.iterdir():
            if not process.name.isascii() or not process.name.isdigit():
                continue
            if time.monotonic() >= deadline:
                result['incomplete_reasons']['deadline'] += 1
                break
            try:
                rows, reasons = _scan_process(process, targets, deadline)
                result['handles'].extend(rows)
                for key, count in reasons.items():
                    result['incomplete_reasons'][key] += count
            except OSError:
                result['incomplete_reasons']['process_unreadable'] += 1
        result['handles'].sort(key=lambda r: (r['pid'], r['file'], r['access']))
        result['status'] = 'incomplete' if any(result['incomplete_reasons'].values()) else 'observed'
    except (OSError, ValueError):
        result['incomplete_reasons']['proc_or_target_unreadable'] += 1
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('database', type=Path)
    args = parser.parse_args()
    print(json.dumps(audit_handles(args.database), separators=(',', ':')))


if __name__ == '__main__':
    main()
