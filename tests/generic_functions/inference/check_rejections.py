"""Check inference rejection wording, positions, count and order in both profiles."""
import json
from pathlib import Path, PurePosixPath
import re
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'generic_types'))
from docs import require, run_command

DIRECTORY = PurePosixPath('tests/generic_functions')
ORACLE = Path(__file__).with_name('rejections.json')


def check_diagnostics(case, code, stdout, stderr):
    require(code == 1 and not stdout, 'expected rejection exit 1 and no C')
    text = stderr.decode('utf-8').replace('\r\n', '\n')
    found = re.findall(r'^error: (.*)\n +--> (.*):(\d+):(\d+)\n', text, re.M)
    actual = [(file, int(line), int(column), reason) for reason, file, line, column in found]
    expected = [(str(DIRECTORY / case['source']), line, column,
                 reason.replace('@source@', str(DIRECTORY / case['source'])))
                for line, column, reason in case['diagnostics']]
    require(text.count('error:') == len(expected) and actual == expected,
            case['source'] + ': diagnostic file/line/column/reason/count/order mismatch: ' + repr(actual))


def check_rejections(compiler, out):
    cases = json.loads(ORACLE.read_text(encoding='utf-8'))
    require(cases and len({case['source'] for case in cases}) == len(cases), 'empty or duplicate rejection cases')
    sources = {p.name for p in ORACLE.parent.parent.glob('inference_rejected*.cyt')}
    require(sources == {case['source'] for case in cases}, 'rejection fixture inventory mismatch')
    out.mkdir(parents=True, exist_ok=False)
    commands, observations = [], []
    for profile, flags in [('hosted', []), ('freestanding', ['--freestanding'])]:
        for case in cases:
            name = profile + '-' + Path(case['source']).stem
            result = run_command(out, commands, name, [compiler, *flags, DIRECTORY / case['source']])
            check_diagnostics(case, *result)
            observations.append({'name': name, 'diagnostics': case['diagnostics'], 'passed': True})
    (out / 'results.json').write_text(json.dumps(observations, indent=2) + '\n', encoding='utf-8')
    print(f'PASS inference rejections cases={len(cases)} observations={len(observations)} logs={out}')


if __name__ == '__main__':
    check_rejections(Path(sys.argv[1]).resolve(), Path(sys.argv[2]))
