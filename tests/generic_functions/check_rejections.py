"""Check fixed CLI diagnostics in both Cytlus output profiles."""
import json
from pathlib import Path, PurePosixPath
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'generic_types'))
from docs import check_rejection, run_command


ARRAY_REASON = 'array element types cannot contain move types'
CASES = [
    ('diagnostics', 'request.cyt', [
        ['arrays.cyt', 1, 29, f'{ARRAY_REASON} (in make::<left.Owned, i32>, requested at @request.cyt@:6:5)'],
        ['arrays.cyt', 1, 29, f'{ARRAY_REASON} (in make::<right.Owned, bool>, requested at @request.cyt@:8:5)'],
        ['arrays.cyt', 1, 29, f'{ARRAY_REASON} (in make::<left.Owned, bool>, requested at @request.cyt@:9:5)'],
    ]),
    ('diagnostics', 'reentry.cyt', [
        ['cycle.cyt', 6, 5, 'generic function re-entry with different type arguments: start::<i32> '
         '(requested at @reentry.cyt@:4:5) --[@cycle.cyt@:2:5] -> bridge --[@cycle.cyt@:6:5] -> start::<bool>'],
    ]),
    ('modules', 'rejected_unreachable.cyt', [
        ['b.cyt', 7, 31, 'object size exceeds the Cytlus limit of 9223372036854775807 bytes '
         '(in large::<i64>, requested at @bad.cyt@:2:20)'],
    ]),
]


def check_rejections(compiler, out):
    out.mkdir(parents=True, exist_ok=False)
    commands = []
    observations = []
    for profile, flags in [('hosted', []), ('freestanding', ['--freestanding'])]:
        for subdirectory, file, diagnostics in CASES:
            directory = PurePosixPath('tests/generic_functions') / subdirectory
            name = f'{profile}-{PurePosixPath(file).stem}'
            result = run_command(out, commands, name, [compiler, *flags, directory / file])
            check_rejection({'diagnostics': diagnostics}, directory, *result)
            observations.append({'name': name, 'diagnostics': diagnostics})
    (out / 'results.json').write_text(json.dumps(observations, indent=2), encoding='utf-8')
    print(f'PASS generic-functions rejections observations={len(observations)} logs={out}')


if __name__ == '__main__':
    check_rejections(Path(sys.argv[1]).resolve(), Path(sys.argv[2]))
