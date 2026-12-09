"""Lossless CI evidence in a standard tar.gz; never extract archive links."""
import argparse
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import shutil
import stat
import tarfile
import tempfile


MANIFEST = 'manifest.json'


def absolute_filesystem_path(path):
    if os.name != 'nt':
        return Path(path).absolute()
    # Archive staging must work without changing Windows long-path settings.
    name = os.path.abspath(path)
    if name.startswith(('\\\\?\\', '\\\\.\\')):
        return Path(name)
    if name.startswith('\\\\'):
        return Path('\\\\?\\UNC\\' + name[2:])
    return Path('\\\\?\\' + name)


def safe_path(name):
    """Use portable relative paths; refuse Windows aliases and traversal."""
    if not isinstance(name, str) or not name or '\\' in name:
        raise ValueError('invalid path')
    for part in name.split('/'):
        if (part in ('', '.', '..') or part[-1] in '. '
                or any(ord(c) < 32 or c in '<>:"|?*' for c in part)
                or part.split('.')[0].rstrip(' ').upper() in
                {'CON', 'PRN', 'AUX', 'NUL', 'CONIN$', 'CONOUT$',
                 *(f'COM{i}' for i in '123456789¹²³'),
                 *(f'LPT{i}' for i in '123456789¹²³')}):
            raise ValueError(f'unsafe path: {name!r}')
    return name


def digest(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def is_reparse_point(info):
    return bool(getattr(info, 'st_file_attributes', 0) &
                getattr(stat, 'FILE_ATTRIBUTE_REPARSE_POINT', 0))


def inventory(root):
    root = absolute_filesystem_path(root)
    if root.is_symlink() or not root.is_dir() or is_reparse_point(root.lstat()):
        raise ValueError('source must be a directory, not a link')
    entries = []
    for path in sorted(root.rglob('*'), key=lambda p: p.relative_to(root).as_posix()):
        name = safe_path(path.relative_to(root).as_posix())
        info = path.lstat()
        if is_reparse_point(info):
            raise ValueError(f'reparse point: {name}')
        if stat.S_ISDIR(info.st_mode):
            entries.append({'path': name, 'kind': 'directory'})
        elif stat.S_ISREG(info.st_mode):
            entries.append({'path': name, 'kind': 'file', 'size': info.st_size,
                            'sha256': digest(path), 'mode': stat.S_IMODE(info.st_mode) & 0o777})
        else:
            raise ValueError(f'not a regular file or directory: {name}')
    validate_entries(entries)
    return entries


def validate_entries(entries):
    paths = {}
    aliases = set()
    for entry in entries:
        name = safe_path(entry['path'])
        alias = name.casefold()
        if name in paths or alias in aliases:
            raise ValueError('duplicate or case-aliased path')
        aliases.add(alias)
        paths[name] = entry['kind']
        if entry['kind'] == 'file':
            if (type(entry['size']) is not int or entry['size'] < 0
                    or type(entry['mode']) is not int or not 0 <= entry['mode'] <= 0o777
                    or len(entry['sha256']) != 64
                    or any(c not in '0123456789abcdef' for c in entry['sha256'])):
                raise ValueError('invalid file metadata')
        elif entry['kind'] != 'directory':
            raise ValueError('invalid entry kind')
    for name in paths:
        for parent in Path(name).parents:
            if parent.as_posix() != '.' and paths.get(parent.as_posix()) != 'directory':
                raise ValueError('missing directory or file used as parent')


def restore(archive, destination):
    archive = absolute_filesystem_path(archive)
    # Drain gzip to verify its trailer/CRC even beyond tar's end markers.
    with gzip.open(archive, 'rb') as compressed:
        while compressed.read(1024 * 1024):
            pass
    destination = absolute_filesystem_path(destination)
    if destination.exists() or destination.is_symlink():
        raise ValueError('destination must not exist')
    destination.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='.evidence-', dir=destination.parent) as work:
        root = Path(work) / 'logs'
        root.mkdir()
        with tarfile.open(archive, 'r:gz') as tar:
            members = tar.getmembers()
            by_name = {m.name: m for m in members}
            if len(by_name) != len(members):
                raise ValueError('duplicate archive member')
            manifest = by_name.get(MANIFEST)
            if manifest is None or not manifest.isfile():
                raise ValueError('missing regular manifest')
            data = json.load(tar.extractfile(manifest))
            if data['version'] != 1:
                raise ValueError('unsupported manifest version')
            entries = data['entries']
            validate_entries(entries)
            expected = {MANIFEST, *('logs/' + e['path'] for e in entries)}
            if set(by_name) != expected:
                raise ValueError('unexpected or missing archive member')
            regular = {}
            for entry in entries:
                name = 'logs/' + entry['path']
                member = by_name[name]
                path = root / entry['path']
                if entry['kind'] == 'directory':
                    if not member.isdir():
                        raise ValueError('invalid directory member')
                    path.mkdir()
                    continue
                if member.isfile():
                    regular[name] = entry
                    payload = member
                    source_path = None
                elif member.islnk() and member.linkname in regular:
                    target = regular[member.linkname]
                    if (target['sha256'], target['size']) != (entry['sha256'], entry['size']):
                        raise ValueError('hardlink content mismatch')
                    payload = by_name[member.linkname]
                    source_path = root / target['path']
                else:
                    raise ValueError('invalid file or hardlink target')
                if payload.size != entry['size']:
                    raise ValueError('size mismatch')
                # No extract()/extractall(): each path receives its own ordinary file.
                # Copy duplicates from the verified staged file, avoiding repeated
                # backwards seeks/decompression through a large gzip archive.
                source_stream = source_path.open('rb') if source_path else tar.extractfile(payload)
                with source_stream as source, path.open('xb') as output:
                    shutil.copyfileobj(source, output)
                if digest(path) != entry['sha256']:
                    raise ValueError('SHA-256 mismatch')
                path.chmod(entry['mode'])
        actual = inventory(root)
        # Windows does not implement POSIX permission bits; content remains exact.
        if os.name == 'nt':
            modes = {e['path']: e['mode'] for e in entries if e['kind'] == 'file'}
            for entry in actual:
                if entry['kind'] == 'file':
                    entry['mode'] = modes[entry['path']]
        if actual != entries:
            raise ValueError('restored inventory mismatch')
        root.rename(destination)
    return data


def pack(source, archive, revision):
    source = absolute_filesystem_path(source)
    archive = absolute_filesystem_path(archive)
    canonical_source = source.resolve()
    # replace() replaces the archive entry itself, so resolve only its parent.
    archive = archive.parent.resolve() / archive.name
    if canonical_source == archive or canonical_source in archive.parents:
        raise ValueError('archive must be outside source')
    entries = inventory(source)
    archive.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='.evidence-', dir=archive.parent) as work:
        candidate = Path(work) / 'evidence.tar.gz'
        data = {'version': 1, 'revision': revision, 'entries': entries}
        seen = {}
        with tarfile.open(candidate, 'w:gz', format=tarfile.PAX_FORMAT) as tar:
            encoded = json.dumps(data, ensure_ascii=False, separators=(',', ':')).encode('utf-8')
            info = tarfile.TarInfo(MANIFEST)
            info.size = len(encoded)
            tar.addfile(info, io.BytesIO(encoded))
            for entry in entries:
                name = 'logs/' + entry['path']
                info = tarfile.TarInfo(name)
                if entry['kind'] == 'directory':
                    info.type = tarfile.DIRTYPE
                    tar.addfile(info)
                    continue
                info.mode = entry['mode']
                key = (entry['sha256'], entry['size'])
                if key in seen:
                    info.type, info.linkname = tarfile.LNKTYPE, seen[key]
                    tar.addfile(info)
                else:
                    seen[key] = name
                    info.size = entry['size']
                    with (source / entry['path']).open('rb') as stream:
                        tar.addfile(info, stream)
        restore(candidate, Path(work) / 'restored')
        if inventory(source) != entries:
            raise ValueError('source changed during packing')
        os.replace(candidate, archive)
    print(json.dumps({'files': sum(e['kind'] == 'file' for e in entries),
                      'source_bytes': sum(e.get('size', 0) for e in entries),
                      'archive_bytes': archive.stat().st_size,
                      'archive_sha256': digest(archive), 'revision': revision}))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest='command', required=True)
    create = commands.add_parser('pack')
    create.add_argument('source')
    create.add_argument('archive')
    create.add_argument('--revision', required=True)
    extract = commands.add_parser('restore')
    extract.add_argument('archive')
    extract.add_argument('destination')
    args = parser.parse_args()
    if args.command == 'pack':
        pack(args.source, args.archive, args.revision)
    else:
        data = restore(args.archive, args.destination)
        print(f"Verified {len(data['entries'])} paths; revision {data['revision']}")


if __name__ == '__main__':
    main()
