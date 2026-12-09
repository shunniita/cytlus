"""Check the move CSV oracle against value and trace mutations."""
import argparse
import csv
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import subprocess


def require(condition, message):
    if not condition:
        raise ValueError(message)


parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--matrix-log', type=Path, required=True)
args = parser.parse_args()
root = Path(__file__).resolve().parents[2]
matrix = args.matrix_log.resolve()
out = root / 'target/test-logs/moves' / ('negative-' + datetime.now(timezone.utc).strftime('%Y%m%dT%H%M%S%fZ'))
out.mkdir(parents=True)
hashes = json.loads((matrix / 'input-hashes.json').read_text(encoding='utf-8-sig'))
require(json.loads((matrix / 'summary.json').read_text(encoding='utf-8-sig'))['failed'] == 0,
        'negative controls require a passing move matrix')
for name in ('cases.csv', 'harness.c', 'record.c', 'negative.py'):
    key = 'tests/moves/' + name
    require(hashlib.sha256((root / key).read_bytes()).hexdigest().upper() == hashes[key].upper(), f'changed input: {key}')
source = matrix / 'generated/hosted.c'
require(hashlib.sha256(source.read_bytes()).hexdigest().upper() == hashes['generated:hosted'].upper(), 'changed generated C')
compiler = json.loads((matrix / 'gcc-version.command.json').read_text(encoding='utf-8-sig'))['executable']
require(hashlib.sha256(Path(compiler).read_bytes()).hexdigest().upper() == hashes['compiler:gcc'].upper(), 'changed GCC executable')
suffix = '.exe' if os.name == 'nt' else ''
commands = []


def run(name, arguments):
    arguments = [str(arg) for arg in arguments]
    result = subprocess.run(arguments, cwd=root, capture_output=True, timeout=60)
    (out / (name + '.stdout.log')).write_bytes(result.stdout)
    (out / (name + '.stderr.log')).write_bytes(result.stderr)
    commands.append({'name': name, 'arguments': arguments, 'working_directory': str(root), 'exit': result.returncode})
    (out / 'commands.json').write_text(json.dumps(commands, indent=2), encoding='utf-8')
    return result


with (root / 'tests/moves/cases.csv').open(encoding='utf-8') as stream:
    case = next(row for row in csv.DictReader(stream) if row['id'] == 'argument_order')
expected = (case['trace'].replace(';', '\n') + '\n' + case['expect'] + '\n').encode()
control = run('control', [matrix / ('gcc-c11-O2/hosted' + suffix), case['function'], case['value']])
require(control.returncode == 0 and not control.stderr and control.stdout.replace(b'\r\n', b'\n') == expected,
        'original executable does not match the argument_order oracle')
mutations = {
    'value': ('harness.c', 'printf("%d\\n", (int)r);', 'printf("%d\\n", (int)r + 1);'),
    'trace': ('record.c', 'printf("%d\\n", (int)v);', 'printf("%d\\n", (int)v + 1);'),
}
results = {}
for name, (filename, before, after) in mutations.items():
    original = (root / 'tests/moves' / filename).read_text(encoding='utf-8')
    require(original.count(before) == 1, f'{name}: expected one mutation site in {filename}')
    mutant = out / (name + '.c')
    mutant.write_text(original.replace(before, after), encoding='utf-8')
    harness = mutant if filename == 'harness.c' else root / 'tests/moves/harness.c'
    record = mutant if filename == 'record.c' else root / 'tests/moves/record.c'
    exe = out / (name + suffix)
    build = run('build-' + name, [compiler, '-std=c11', '-O2', '-Wall', '-Wextra', '-Werror', '-pedantic-errors',
                                '-Werror=implicit-function-declaration', '-Werror=unused-function', source, harness, record, '-o', exe])
    require(build.returncode == 0 and not build.stderr, f'{name}: build failed: {build.stderr!r}')
    result = run('run-' + name, [exe, case['function'], case['value']])
    actual = result.stdout.replace(b'\r\n', b'\n')
    require(result.returncode == 0 and not result.stderr and actual != expected,
            f'{name}: expected a successful run with changed output')
    expected_lines, actual_lines = expected.splitlines(), actual.splitlines()
    if name == 'value':
        require(actual_lines[:-1] == expected_lines[:-1] and actual_lines[-1] != expected_lines[-1],
                'value mutation must change only the returned value')
    else:
        require(actual_lines[:-1] != expected_lines[:-1] and actual_lines[-1] == expected_lines[-1],
                'trace mutation must change the trace and preserve the returned value')
    results[name] = {'detected': True, 'expected': expected.decode(), 'actual': actual.decode(),
                     'mutation_sha256': hashlib.sha256(mutant.read_bytes()).hexdigest()}
(out / 'result.json').write_text(json.dumps({'matrix_log': str(matrix), 'case': case, 'mutations': results}, indent=2), encoding='utf-8')
print(f'PASS negative control: value and trace mutations detected; logs: {out}')
