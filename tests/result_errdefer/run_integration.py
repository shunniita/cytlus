"""CLI/C integration; --boundaries adds Task 5.2 language and termination cases."""

import argparse
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys


ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / 'tests/result_errdefer'


def save(path, value):
    path.write_text(json.dumps(value, indent=2) + '\n', encoding='utf-8')


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def run(command, folder, label, expected_exit=0):
    result = subprocess.run([str(arg) for arg in command], cwd=ROOT,
                            capture_output=True, timeout=120)
    (folder / (label + '.stdout')).write_bytes(result.stdout)
    (folder / (label + '.stderr')).write_bytes(result.stderr)
    save(folder / (label + '.json'), {'command': [str(arg) for arg in command],
                                     'exit': result.returncode, 'expected_exit': expected_exit})
    if result.returncode != expected_exit:
        raise RuntimeError(f'{label}: exit {result.returncode}: {result.stderr!r}')
    return result


def check_runtime(args, folder, label, exe, cases, profile):
    for case in cases:
        expected_exit = case.get('exit', 0)
        if isinstance(expected_exit, dict):
            expected_exit = expected_exit[profile]
        if args.negative_control == 'exit' and expected_exit != 0:
            expected_exit += 1
        result = run([exe, case['mode']], folder, label + '-' + case['name'], expected_exit)
        expected = case['stdout'].encode()
        if args.negative_control == 'stdout':
            expected += b'!'
        if result.stdout.replace(b'\r\n', b'\n') != expected or result.stderr:
            raise RuntimeError(f"{label}/{case['name']}: expected {expected!r}, "
                               f'actual {result.stdout!r}, stderr={result.stderr!r}')
    return len(cases)


def runtime_suite(args, folder, compiler, compilers, source, harness, cases_path, *, standard="c11"):
    folder.mkdir(exist_ok=True)
    cases = json.loads(cases_path.read_text(encoding='utf-8'))
    count = 0
    for profile in ('hosted', 'freestanding'):
        generated = folder / (profile + '.c')
        flags = ['--freestanding'] if profile == 'freestanding' else []
        generated.write_bytes(run([compiler, *flags, source], folder,
                                  'transpile-' + profile).stdout)
        for name, cc in compilers.items():
            label = profile + '-' + name
            common = [cc, '-std=' + standard, '-O2', '-Wall', '-Wextra', '-Werror',
                      '-pedantic-errors', '-include', ROOT / 'tests/e2e/c23_reserved_name_probe.h']
            obj = folder / (label + '.o')
            flags = ['-ffreestanding', '-fno-builtin'] if profile == 'freestanding' else []
            run(common + flags + ['-c', generated, '-o', obj], folder, label + '-compile')
            exe = folder / (label + ('.exe' if sys.platform == 'win32' else ''))
            run(common + [obj, harness, '-o', exe], folder, label + '-link')
            count += check_runtime(args, folder, label, exe, cases, profile)
    return count


def check_rejection(result, case, entry):
    message = ('error: ' + case['message']).encode()
    source = entry.read_text(encoding='utf-8')
    start = source.rindex(case['needle'])
    line = source.count('\n', 0, start) + 1
    column = start - source.rfind('\n', 0, start)
    site = f'--> {entry}:{line}:{column}'.encode()
    stderr = result.stderr.replace(b'\r\n', b'\n')
    if result.stdout or stderr.count(b'error: ') != 1 or message not in stderr.splitlines():
        raise RuntimeError(f"{case['name']}: expected one diagnostic {message!r}, got {stderr!r}")
    if site not in [line.strip() for line in stderr.splitlines()]:
        raise RuntimeError(f"{case['name']}: expected diagnostic site {site!r}, got {stderr!r}")
    caret = b' ' * column + b'^' * case['span']
    if not any(line.split(b'|', 1)[-1] == caret for line in stderr.splitlines()):
        raise RuntimeError(f"{case['name']}: incorrect diagnostic span: {stderr!r}")


def rejection_suite(folder, compiler, cases_path):
    cases = json.loads(cases_path.read_text(encoding='utf-8'))
    for case in cases:
        destination = folder / case['name']
        destination.mkdir(parents=True)
        for name, text in case['files'].items():
            (destination / name).write_bytes(text.encode('utf-8'))
        entry = destination / 'main.cyt'
        for profile in ('hosted', 'freestanding'):
            flags = ['--freestanding'] if profile == 'freestanding' else []
            result = run([compiler, *flags, entry], destination, profile, expected_exit=1)
            check_rejection(result, case, entry)
    return 2 * len(cases)


def verify(args, folder):
    compiler = args.compiler.resolve(strict=True)
    suites = [('integration', 'integration')]
    if args.boundaries:
        suites += [('let-else-loop', 'integration'), ('termination', 'termination'),
                   ('forms', 'integration'), ('closure-cleanup', 'integration')]
    files = {Path(__file__).resolve(), FIXTURES / 'cleanup.cyt',
             ROOT / 'tests/e2e/c23_reserved_name_probe.h'}
    for name, harness in suites:
        files.update([FIXTURES / (name + '.cyt'), FIXTURES / (harness + '.c'),
                      FIXTURES / (name + '-cases.json')])
    rejections = FIXTURES / 'rejection-cases.json'
    if args.boundaries:
        files.update([rejections, FIXTURES / 'closure_trace.cyt'])
    compilers = {name: shutil.which(name) for name in ('gcc', 'clang')}
    if not all(compilers.values()):
        raise RuntimeError('both GCC and Clang are required')
    hashes = {str(p.relative_to(ROOT)): digest(p) for p in sorted(files)}
    compiler_hash = digest(compiler)
    save(folder / 'inputs.json', {
        'compiler': str(compiler), 'compiler_sha256': compiler_hash,
        'inputs_sha256': hashes, 'python': sys.version,
        'head': run(['git', 'rev-parse', 'HEAD'], folder, 'head').stdout.decode().strip(),
    })
    for name, cc in compilers.items():
        run([cc, '--version'], folder, name + '-version')
    counts = {}
    for name, harness in suites:
        destination = folder / name if args.boundaries else folder
        counts[name] = runtime_suite(args, destination, compiler, compilers,
                                    FIXTURES / (name + '.cyt'), FIXTURES / (harness + '.c'),
                                    FIXTURES / (name + '-cases.json'))
    if args.boundaries:
        counts['rejected'] = rejection_suite(folder / 'rejected', compiler, rejections)
    if digest(compiler) != compiler_hash:
        raise RuntimeError('compiler changed during the run')
    if any(digest(ROOT / p) != expected for p, expected in hashes.items()):
        raise RuntimeError('input changed during the run')
    save(folder / 'counts.json', counts)
    return sum(counts.values())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('compiler', type=Path)
    parser.add_argument('--negative-control', nargs='?', const='stdout', choices=('stdout', 'exit'))
    parser.add_argument('--boundaries', action='store_true')
    args = parser.parse_args()
    if args.negative_control == 'exit' and not args.boundaries:
        parser.error('--negative-control exit requires --boundaries')
    stamp = datetime.now(timezone.utc).strftime('%Y%m%dT%H%M%S%fZ')
    task = 'task-5.2' if args.boundaries else 'task-4'
    folder = ROOT / 'target/test-logs/result-errdefer' / task / ('integration-' + stamp)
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
