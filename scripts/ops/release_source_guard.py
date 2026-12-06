"""Verify a frozen source archive and report workspace drift without modifying files."""
import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import sys
import tarfile

HEX = re.compile(r'^[0-9a-f]{64}$')
MAX_FILES = 5000
MAX_ARCHIVE_BYTES = 100 * 1024 * 1024
MAX_FILE_BYTES = 16 * 1024 * 1024
MAX_TOTAL_BYTES = 256 * 1024 * 1024
MAX_SCAN_FILES = 50_000
SCAN_DIRS = ('src', 'tests', 'fixtures', 'config', 'web', 'examples', 'benches', '.cargo')
ROOT_BUILD_FILES = ('Cargo.toml', 'Cargo.lock', 'build.rs', 'rust-toolchain', 'rust-toolchain.toml')
SKIP_DIRS = {'.git', '.runtime', 'target', 'node_modules', '__pycache__'}

def digest_file(path):
    with path.open('rb') as f:
        digest=hashlib.sha256()
        for chunk in iter(lambda:f.read(1024*1024),b''): digest.update(chunk)
        return digest.hexdigest()

def safe_name(name):
    if not isinstance(name,str) or not name or any(c in name for c in ('\\', ':', '\x00')):
        return False
    path=PurePosixPath(name)
    return bool(path.parts) and not path.is_absolute() and path.as_posix()==name and all(part not in ('.','..') for part in path.parts)

def has_symlink(root, name):
    current=root
    for part in PurePosixPath(name).parts:
        current=current/part
        if current.is_symlink(): return True
    return False

def fail_walk(error):
    raise error

def check(manifest_path, archive_path, workspace_path, expected_revision=None):
    if manifest_path.stat().st_size > 2*1024*1024 or archive_path.stat().st_size > MAX_ARCHIVE_BYTES:
        raise ValueError('source manifest or archive exceeds size limit')
    manifest=json.loads(manifest_path.read_text(encoding='utf8'))
    files=manifest.get('files')
    if not isinstance(files,dict) or not 0<len(files)<=MAX_FILES:
        raise ValueError('invalid source file list')
    if any(not safe_name(n) or not isinstance(h,str) or not HEX.fullmatch(h) for n,h in files.items()):
        raise ValueError('unsafe source path or invalid file digest')
    revision=hashlib.sha256(json.dumps(files,sort_keys=True,separators=(',',':')).encode()).hexdigest()
    if manifest.get('sourceRevision') != revision or (expected_revision is not None and expected_revision != revision):
        raise ValueError('source revision mismatch')
    if digest_file(archive_path)!=manifest.get('archiveSha256'):
        raise ValueError('source archive digest mismatch')
    seen=set();total=0
    with tarfile.open(archive_path,'r:gz') as tar:
        for member in tar:
            name=member.name
            if not member.isfile() or not safe_name(name) or name not in files or name in seen or member.size>MAX_FILE_BYTES:
                raise ValueError('invalid archive member')
            total+=member.size
            if total>MAX_TOTAL_BYTES: raise ValueError('archive contents exceed size limit')
            stream=tar.extractfile(member)
            digest=hashlib.sha256()
            for chunk in iter(lambda:stream.read(1024*1024),b''): digest.update(chunk)
            if digest.hexdigest()!=files[name]: raise ValueError('archive member digest mismatch')
            seen.add(name)
    if seen!=set(files): raise ValueError('archive is incomplete')
    root=workspace_path.resolve(strict=True)
    if not root.is_dir(): raise ValueError('workspace is not a directory')
    changed=[];missing=[];unsafe=[]
    for name,expected in sorted(files.items()):
        p=root.joinpath(*PurePosixPath(name).parts)
        if has_symlink(root,name): unsafe.append(name)
        elif not p.is_file(): missing.append(name)
        elif p.stat().st_size>MAX_FILE_BYTES or digest_file(p)!=expected: changed.append(name)
    extra=set();scanned=0
    for dirname in SCAN_DIRS:
        start=root/dirname
        if start.is_symlink():
            extra.add(dirname+'/ [symlink]');continue
        if not start.is_dir(): continue
        for directory,dirs,names in os.walk(start,followlinks=False,onerror=fail_walk):
            base=Path(directory)
            for d in list(dirs):
                p=base/d
                if p.is_symlink(): extra.add(p.relative_to(root).as_posix()+'/ [symlink]');dirs.remove(d)
                elif d in SKIP_DIRS: dirs.remove(d)
            for n in names:
                scanned+=1
                if scanned>MAX_SCAN_FILES: raise ValueError('workspace scan exceeds file limit')
                p=base/n;name=p.relative_to(root).as_posix()
                if name not in files: extra.add(name)
    for name in ROOT_BUILD_FILES:
        p=root/name
        if (p.is_file() or p.is_symlink()) and name not in files: extra.add(name)
    extra=sorted(extra)
    return {'revision':revision,'archiveVerified':True,'workspaceMatches':not(changed or missing or unsafe or extra),
            'changedCount':len(changed),'missingCount':len(missing),'unsafeCount':len(unsafe),'extraCount':len(extra),
            'changed':changed,'missing':missing,'unsafe':unsafe,'extra':extra,
            'extraScanScope':list(SCAN_DIRS)+list(ROOT_BUILD_FILES)}

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--manifest',type=Path,required=True)
    parser.add_argument('--archive',type=Path,required=True)
    parser.add_argument('--workspace',type=Path,required=True)
    parser.add_argument('--expected-revision')
    args=parser.parse_args()
    try: result=check(args.manifest,args.archive,args.workspace,args.expected_revision)
    except (OSError,ValueError,KeyError,TypeError,tarfile.TarError) as error:
        print(json.dumps({'verified':False,'error':str(error)},ensure_ascii=False));return 2
    for key in ('changed','missing','unsafe','extra'):
        result[key]=result[key][:25]
    print(json.dumps(result,ensure_ascii=False,indent=2))
    return 0 if result['workspaceMatches'] else 1

if __name__=='__main__': sys.exit(main())
