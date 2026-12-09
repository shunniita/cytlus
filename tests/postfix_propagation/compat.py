"""Compare two explicit compilers on the same frozen CLI inputs."""

import argparse
from collections import Counter
from datetime import datetime, timezone
from hashlib import sha256
from pathlib import Path
import sys

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT / 'tests/result_errdefer'))
from compat import assert_equal, freeze_inputs, observe
sys.path.insert(0, str(ROOT / 'tests/generic_types'))
from compatibility import digest, require, save

REFERENCE = '.kiro/specs/postfix-propagation/verification/explicit-result.cyt'
POSTFIX = ('postfix-valid.cyt', 'postfix-wrong-type.cyt')
QUESTION_SITES = {
    'question-standalone.cyt': [(1, 24)],
    'question-prefix.cyt': [(1, 38)],
    'declaration-error.cyt': [(1, 4)],
    'type-error.cyt': [(1, 27)],
    'diagnostic-order.cyt': [(2, 5), (3, 16), (4, 5)],
    'postfix-valid.cyt': [(4, 23)],
    'postfix-wrong-type.cyt': [(1, 39)],
}


def signature(result):
    return [result[0], *(sha256(data).hexdigest() for data in result[1:])]


def stage(folder):
    entries, hashes, inventory_hash = freeze_inputs(folder)
    additions = [REFERENCE, *('tests/postfix_propagation/' + name for name in (
        'question-text.cyt', 'question-standalone.cyt', 'question-prefix.cyt',
        'declaration-error.cyt', 'type-error.cyt', 'diagnostic-order.cyt', *POSTFIX))]
    for path in additions:
        data = (ROOT / path).read_bytes()
        destination = folder / path
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_bytes(data)
        entries[path] = []
        hashes[path] = digest(destination)
    return entries, hashes, inventory_hash


def check_baseline(path, result):
    name = Path(path).name
    if path == REFERENCE or name == 'question-text.cyt':
        require(result[0] == 0 and result[1] and not result[2], 'expected acceptance: ' + path)
    if name in QUESTION_SITES:
        require(result[0] == 1 and not result[1], 'expected empty-output rejection: ' + path)
        sites = [line for line in result[2].splitlines() if line.startswith(b' --> ')]
        expected = [f' --> {path}:{line}:{column}'.encode() for line, column in QUESTION_SITES[name]]
        require(sites == expected, 'unknown-character sites/order changed: ' + path)
        require(result[2].count(b'error: unknown character `?`') == len(expected),
                'expected old unknown-character diagnostics: ' + path)


def check_postfix(path, result, stage):
    code, stdout, stderr = result
    if stage == 'enabled' and Path(path).name == 'postfix-valid.cyt':
        require(code == 0 and stdout and not stderr, 'valid postfix must translate: ' + path)
    else:
        require(code == 1 and not stdout and stderr, 'postfix must reject without C: ' + path)
        line, column = QUESTION_SITES[Path(path).name][0]
        require(f' --> {path}:{line}:{column}'.encode() in stderr.splitlines(),
                'postfix diagnostic must point at ?: ' + path)
        require(b'unknown character' not in stderr and b'panic' not in stderr,
                'expected deliberate postfix diagnostic: ' + path)
        if stage == 'enabled':
            require(b'Result' in stderr, 'expected Result type diagnostic: ' + path)


def compare_from_result(path, old, new):
    """The Result-only compiler is the baseline for the Option extension."""
    name = Path(path).name
    if name in POSTFIX:
        check_postfix(path, old, 'enabled')
    if name == 'postfix-wrong-type.cyt':
        message = b'postfix `?` requires a bundled std.Result operand'
        require(old[2].count(message) == 1, 'unexpected Result-only diagnostic')
        expected = old[2].replace(message, b'postfix `?` requires a bundled std.Result or std.Option operand')
        assert_equal((old[0], old[1], expected), new, path)
        return 'updated_operand_diagnostic'
    assert_equal(old, new, path)
    return 'accepted' if old[0] == 0 else 'rejected'


def compare(args, folder):
    inputs = folder / 'inputs'
    entries, hashes, inventory_hash = stage(inputs)
    compilers = {'start': args.start.resolve(strict=True), 'current': args.current.resolve(strict=True)}
    identities = {name: {'path': str(path), 'sha256': digest(path)} for name, path in compilers.items()}
    expected_keys = {f'tests/postfix_propagation/{name}|{profile}'
                     for name in POSTFIX for profile in ('hosted', 'freestanding')}
    save(folder / 'run.json', {'argv': sys.argv, 'compilers': identities, 'python': sys.version,
         'runner_sha256': digest(__file__), 'postfix_stage': args.postfix_stage,
         'helpers': {path: digest(ROOT / path) for path in (
             'tests/result_errdefer/compat.py', 'tests/generic_types/compatibility.py')}})
    save(folder / 'inputs.json', {'entries': entries, 'sha256': hashes, 'inventory_sha256': inventory_hash})
    counts = Counter()
    mutation_done = False
    for profile in ('hosted', 'freestanding'):
        for index, path in enumerate(entries):
            key = f'{path}|{profile}'
            old, new = [observe(compiler, inputs, folder / name / profile / f'{index:03d}', path, profile)
                        for name, compiler in compilers.items()]
            if args.negative_control and not mutation_done:
                field = ('exit', 'stdout', 'stderr').index(args.negative_control)
                altered = list(new)
                altered[field] += 1 if field == 0 else b'!'
                new = tuple(altered)
                save(folder / 'negative-control.json', {'key': key, 'field': args.negative_control,
                     'original': signature(old), 'altered': signature(new)})
                (folder / 'altered.stdout.log').write_bytes(new[1])
                (folder / 'altered.stderr.log').write_bytes(new[2])
                mutation_done = True
            if args.postfix_stage == 'stable':
                assert_equal(old, new, key)
                counts['accepted' if old[0] == 0 else 'rejected'] += 1
                continue
            if args.postfix_stage == 'option':
                counts[compare_from_result(path, old, new)] += 1
                continue
            check_baseline(path, old)
            if args.postfix_stage != 'baseline' and key in expected_keys:
                check_postfix(path, new, args.postfix_stage)
                counts['intentional_postfix_change'] += 1
            else:
                assert_equal(old, new, key)
                counts['old_postfix_rejection' if key in expected_keys else
                       ('accepted' if old[0] == 0 else 'rejected')] += 1
    require(counts['accepted'] > 0 and counts['rejected'] > 0, 'vacuous corpus')
    for path, expected in hashes.items():
        require(digest(inputs / path) == digest(ROOT / path) == expected, 'input changed during run: ' + path)
    for name, compiler in compilers.items():
        require(digest(compiler) == identities[name]['sha256'], 'compiler changed during run: ' + name)
    require(digest(ROOT / 'tests/let_else/compat/inventory.json') == inventory_hash,
            'inventory changed during run')
    save(folder / 'summary.json', {'passed': True, 'counts': counts,
         'entry_count': len(entries), 'input_file_count': len(hashes), 'exclusions': []})
    print('PASS postfix compatibility:', dict(counts), 'logs=' + str(folder))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('start', type=Path)
    parser.add_argument('current', type=Path)
    parser.add_argument('--negative-control', choices=('exit', 'stdout', 'stderr'))
    parser.add_argument('--postfix-stage', choices=('baseline', 'syntax', 'enabled', 'option', 'stable'), default='baseline',
                        help='baseline bytes; syntax rejection; enabled Result; option compares against Result-only; '
                             'stable requires exact exit, stdout and stderr for every input')
    args = parser.parse_args()
    stamp = datetime.now(timezone.utc).strftime('%Y%m%dT%H%M%S%fZ')
    folder = ROOT / 'target/test-logs/postfix-propagation/task-1' / stamp
    folder.mkdir(parents=True, exist_ok=False)
    try:
        compare(args, folder)
    except (OSError, RuntimeError, ValueError, KeyError, TypeError) as error:
        save(folder / 'failure.json', {'passed': False, 'error': str(error)})
        print('FAIL postfix compatibility:', error, 'logs=' + str(folder))
        sys.exit(1)
