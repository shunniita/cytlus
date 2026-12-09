"""Compare two explicit Cytlus binaries; keep raw CLI evidence under target/."""

import argparse
from collections import Counter
from datetime import datetime, timezone
import json
from pathlib import Path
import sys

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'tests/generic_types'))
from compatibility import digest, require, run, save


FOCUS = {
    'tests/defer/defer.cyt': 0,
    'tests/generic_types/matrix.cyt': 0,
    'tests/generic_functions/matrix.cyt': 0,
    'tests/generic_functions/diagnostics/request.cyt': 1,
    'tests/standard_option_result/matrix.cyt': 0,
    'tests/result_errdefer/let-else-accepted.cyt': 0,
    'tests/result_errdefer/let-else-rejected.cyt': 1,
    'tests/result_errdefer/move-protected.cyt': 1,
    'tests/result_errdefer/move-let-else-protected.cyt': 1,
    'tests/result_errdefer/result-rejected.cyt': 1,
}
KEYWORD = 'tests/result_errdefer/keyword-identifier.cyt'


def freeze_inputs(folder):
    inventory = ROOT / 'tests/let_else/compat/inventory.json'
    entries = json.loads(inventory.read_bytes())['entries']
    for path in FOCUS:
        entries.setdefault(path, [])
    entries[KEYWORD] = []
    paths = sorted({p for entry, support in entries.items() for p in (entry, *support)})
    hashes = {}
    for path in paths:
        source = (ROOT / path).resolve()
        destination = (folder / path).resolve()
        require(source.is_relative_to(ROOT) and destination.is_relative_to(folder),
                'input escapes root: ' + path)
        data = source.read_bytes()
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_bytes(data)
        hashes[path] = digest(destination)
    return entries, hashes, digest(inventory)


def observe(compiler, inputs, folder, path, profile):
    flags = ['--freestanding'] if profile == 'freestanding' else []
    record, stdout, stderr = run(folder, 'translate', [compiler, *flags, path],
                                 timeout=30, cwd=inputs)
    result = record['exit'], stdout, stderr
    require((result[0], bool(stdout), bool(stderr)) in {
        (0, True, False), (1, False, True), (1, True, True),
    }, f'invalid compiler observation: {path} [{profile}], exit={result[0]}')
    return result


def assert_equal(old, new, label):
    for field, expected, actual in zip(('exit', 'stdout', 'stderr'), old, new):
        require(expected == actual, f'{label}: {field} differs')


def check_observation(old, new, path, profile, args, folder):
    label = f'{path} [{profile}]'
    expected = 0 if path == KEYWORD else FOCUS.get(path)
    if expected is not None:
        require(old[0] == expected, f'baseline classification changed: {label}')
    if path == KEYWORD:
        if args.keyword_rejection:
            site = f' --> {KEYWORD}:2:9'.encode('utf-8')
            require(new[0] == 1 and not new[1] and site in new[2].splitlines(),
                    f'expected reserved identifier diagnostic at 2:9: {label}')
        else:
            assert_equal(old, new, label)
        return {'profile': profile, 'start_exit': old[0], 'current_exit': new[0],
                'intentional_change': args.keyword_rejection}
    if args.negative_control:
        field = ('exit', 'stdout', 'stderr').index(args.negative_control)
        altered = list(new)
        altered[field] = new[field] + (1 if field == 0 else b'!')
        save(folder / 'negative-control.json', {'case': label, 'field': args.negative_control})
        (folder / 'altered.stdout.log').write_bytes(altered[1])
        (folder / 'altered.stderr.log').write_bytes(altered[2])
        save(folder / 'altered.exit.json', altered[0])
        assert_equal(old, tuple(altered), label)
        raise RuntimeError('negative control was not detected')
    assert_equal(old, new, label)
    return None


def compare(args, folder):
    inputs = folder / 'inputs'
    entries, hashes, inventory_hash = freeze_inputs(inputs)
    compilers = {'start': args.start.resolve(strict=True),
                 'current': args.current.resolve(strict=True)}
    identities = {name: {'path': str(path), 'sha256': digest(path)}
                  for name, path in compilers.items()}
    save(folder / 'inputs.json', {'inventory_path': 'tests/let_else/compat/inventory.json',
         'inventory_sha256': inventory_hash, 'entries': entries, 'sha256': hashes})
    save(folder / 'run.json', {'argv': sys.argv, 'compilers': identities,
         'python': sys.version, 'runner_sha256': digest(__file__),
         'support_sha256': digest(ROOT / 'tests/generic_types/compatibility.py'),
         'keyword_rejection': args.keyword_rejection, 'negative_control': args.negative_control})
    counts = {profile: Counter() for profile in ('hosted', 'freestanding')}
    controls = []
    for profile in counts:
        for index, path in enumerate(entries):
            results = [observe(compiler, inputs, folder / name / profile / f'{index:03d}',
                               path, profile) for name, compiler in compilers.items()]
            old, new = results
            control = check_observation(old, new, path, profile, args, folder)
            if control is None:
                counts[profile]['accepted' if old[0] == 0 else 'rejected'] += 1
            else:
                controls.append(control)
    for profile, count in counts.items():
        require(count['accepted'] > 0 and count['rejected'] > 0,
                'missing accepted/rejected cases: ' + profile)
    for path, expected in hashes.items():
        require(digest(inputs / path) == expected, 'frozen input changed: ' + path)
        require(digest(ROOT / path) == expected, 'checkout input changed: ' + path)
    require(digest(ROOT / 'tests/let_else/compat/inventory.json') == inventory_hash,
            'inventory changed during comparison')
    for name, compiler in compilers.items():
        require(digest(compiler) == identities[name]['sha256'], 'compiler changed: ' + name)
    summary = {'passed': True, 'compatibility': counts, 'keyword_controls': controls,
               'entry_count': len(entries), 'input_file_count': len(hashes)}
    save(folder / 'summary.json', summary)
    print('PASS result-errdefer compatibility:', json.dumps(summary), 'logs=' + str(folder))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('start', type=Path)
    parser.add_argument('current', type=Path)
    parser.add_argument('--keyword-rejection', action='store_true',
                        help='require the current compiler to reject the old errdefer identifier')
    parser.add_argument('--negative-control', choices=('exit', 'stdout', 'stderr'),
                        help='alter one current observation and fail the ordinary comparison')
    args = parser.parse_args()
    stamp = datetime.now(timezone.utc).strftime('%Y%m%dT%H%M%S%fZ')
    folder = ROOT / 'target/test-logs/result-errdefer/task-1' / ('compat-' + stamp)
    folder.mkdir(parents=True, exist_ok=False)
    try:
        compare(args, folder)
    except (OSError, RuntimeError, ValueError, KeyError, TypeError) as error:
        save(folder / 'failure.json', {'passed': False, 'error': str(error)})
        print('FAIL result-errdefer compatibility:', error, 'logs=' + str(folder))
        sys.exit(1)
