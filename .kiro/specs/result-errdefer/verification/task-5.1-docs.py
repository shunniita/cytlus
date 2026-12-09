"""Extract and execute the errdefer guide with independent semantic oracles."""
import argparse
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[4]
DOCUMENT = ROOT / 'docs/LANGUAGE_SPEC.md'
EXPECTED = (
    b'10 30 27 => 7; acquired=1 received=1 closed=1\n',
    b'10 27 => -9; acquired=1 received=0 closed=1\n',
    b'10 => 42; acquired=1 received=0 closed=0\n',
)
REJECTED = {
    'nested': ('`errdefer` is only allowed directly in a function body', 7, 9, 'errdefer'),
    'dynamic_move': ('cannot move a value protected by errdefer', 10, 19, 'h'),
}


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def save(path, data):
    path.write_text(json.dumps(data, ensure_ascii=False, indent=2), encoding='utf-8')


def run(folder, label, command):
    result = subprocess.run([str(arg) for arg in command], cwd=ROOT,
                            capture_output=True, timeout=60)
    (folder / (label + '.stdout')).write_bytes(result.stdout)
    (folder / (label + '.stderr')).write_bytes(result.stderr)
    save(folder / (label + '.json'), {'command': [str(arg) for arg in command],
                                     'exit': result.returncode})
    return result


def successful(folder, label, command):
    result = run(folder, label, command)
    require(result.returncode == 0 and not result.stderr,
            f'{label}: exit={result.returncode}, stderr={result.stderr!r}')
    return result.stdout


def verify(args, folder):
    compiler = args.compiler.resolve(strict=True)
    files = [DOCUMENT, ROOT / 'docs/TAGGED_UNIONS.md',
             ROOT / '.kiro/steering/tech.md', Path(__file__).resolve(), compiler]
    hashes = {str(path): digest(path) for path in files}
    save(folder / 'inputs.json', {
        'head': run(folder, 'head', ['git', 'rev-parse', 'HEAD']).stdout.decode().strip(),
        'sha256': hashes,
    })
    found = re.findall(r'<!-- errdefer-example: ([a-z_]+) -->\s*```\w+\n(.*?)```',
                       DOCUMENT.read_text(encoding='utf-8'), re.S)
    blocks = dict(found)
    require(len(found) == len(blocks) == 5, 'expected five distinct marked blocks')
    require(set(blocks) == {'ownership', 'observer', 'expected', *REJECTED},
            'documentation block inventory differs')
    require(blocks['expected'].encode() == b''.join(EXPECTED),
            'documented output differs from the semantic oracle')
    sources = {}
    for name in ('ownership', *REJECTED):
        source = folder / (name + '.cyt')
        source.write_text(blocks[name], encoding='utf-8', newline='\n')
        sources[name] = source
    observer = folder / 'observe.c'
    observer.write_text(blocks['observer'], encoding='utf-8', newline='\n')
    save(folder / 'extracted-sha256.json', {p.name: digest(p) for p in [*sources.values(), observer]})
    compilers = {name: shutil.which(name) for name in ('gcc', 'clang')}
    require(all(compilers.values()), 'both GCC and Clang are required')
    for name, cc in compilers.items():
        successful(folder, name + '-version', [cc, '--version'])
    observations = []
    for profile in ('hosted', 'freestanding'):
        flags = ['--freestanding'] if profile == 'freestanding' else []
        for name, (message, line, column, token) in REJECTED.items():
            result = run(folder, profile + '-' + name, [compiler, *flags, sources[name]])
            stderr = result.stderr.decode('utf-8')
            require(result.returncode == 1 and not result.stdout and stderr.count('error:') == 1,
                    f'{profile}/{name}: expected exit 1, one diagnostic, no C')
            require(stderr.splitlines()[0] == 'error: ' + message
                    and f'{sources[name]}:{line}:{column}' in stderr,
                    f'{profile}/{name}: unexpected diagnostic: {stderr}')
            text = blocks[name].splitlines()[line - 1]
            require(text[column - 1:column - 1 + len(token)] == token,
                    name + ': expected span no longer identifies the intended token')
            underline = ' ' * len(str(line)) + ' | ' + ' ' * (column - 1) + '^' * len(token)
            require(underline in stderr.splitlines(), name + ': diagnostic span length differs')
            observations.append({'profile': profile, 'case': name, 'exit': 1,
                                 'line': line, 'column': column, 'token': token, 'length': len(token)})
        generated = folder / (profile + '.c')
        generated.write_bytes(successful(folder, profile + '-transpile',
                                         [compiler, *flags, sources['ownership']]))
        for name, cc in compilers.items():
            label = profile + '-' + name
            common = [cc, '-std=c11', '-O2', '-Wall', '-Wextra', '-Werror', '-pedantic-errors']
            obj = folder / (label + '.o')
            cflags = ['-ffreestanding', '-fno-builtin'] if flags else []
            successful(folder, label + '-compile', [*common, *cflags, '-c', generated, '-o', obj])
            exe = folder / (label + ('.exe' if sys.platform == 'win32' else ''))
            successful(folder, label + '-link', [*common, obj, observer, '-o', exe])
            for mode, expected in enumerate(EXPECTED):
                actual = successful(folder, label + '-run-' + str(mode), [exe, mode])
                if args.negative_control:
                    expected += b'!'
                require(actual.replace(b'\r\n', b'\n') == expected,
                        f'{label}/{mode}: runtime oracle mismatch: {actual!r} != {expected!r}')
                observations.append({'profile': profile, 'cc': name, 'mode': mode,
                                     'exit': 0, 'stdout': actual.decode()})
    require(all(digest(path) == hashes[str(path)] for path in files), 'inputs changed during verification')
    save(folder / 'observations.json', observations)
    return len(observations)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('compiler', type=Path)
    parser.add_argument('--negative-control', action='store_true')
    args = parser.parse_args()
    stamp = datetime.now(timezone.utc).strftime('%Y%m%dT%H%M%S%fZ')
    folder = ROOT / 'target/test-logs/result-errdefer/task-5.1' / stamp
    folder.mkdir(parents=True)
    try:
        count = verify(args, folder)
    except (OSError, ValueError, RuntimeError, subprocess.TimeoutExpired) as error:
        save(folder / 'summary.json', {'passed': False, 'error': str(error)})
        print(f'FAIL: {error}; logs={folder}')
        return 1
    save(folder / 'summary.json', {'passed': True, 'observations': count})
    print(f'PASS: {count} observations; logs={folder}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
