"""Verify that removing a reference update breaks the CSV oracle."""
import argparse
import csv
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
from datetime import datetime, timezone

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--matrix-log', type=Path, required=True)
args = parser.parse_args()
root = Path(__file__).resolve().parents[2]
matrix = args.matrix_log.resolve()
suffix = '.exe' if os.name == 'nt' else ''
out = root / 'target/test-logs/reference-negative' / datetime.now(timezone.utc).strftime('%Y%m%dT%H%M%S%fZ')
out.mkdir(parents=True)
hashes = json.loads((matrix / 'input-hashes.json').read_text(encoding='utf-8-sig'))
if not (json.loads((matrix / 'summary.json').read_text(encoding='utf-8-sig'))['failed'] == 0):
    raise AssertionError('Reference validation failed')
for name in ('cases.csv', 'harness.c', 'record.c'):
    relative = 'tests/references/' + name
    if not (hashlib.sha256((root / relative).read_bytes()).hexdigest().upper() == hashes[relative].upper()):
        raise AssertionError(relative)
original_path = matrix / 'generated/hosted.c'
if not (hashlib.sha256(original_path.read_bytes()).hexdigest().upper() == hashes['generated:hosted'].upper()):
    raise AssertionError('Reference validation failed')
original = original_path.read_text(encoding='utf-8-sig')
mutated, count = re.subn(r'void add\(i32 \*p, i32 amount\) \{.*?\n\}', 'void add(i32 *p, i32 amount) { (void)p; (void)amount; }', original, flags=re.S)
if not (count == 1 and mutated != original):
    raise AssertionError('Reference validation failed')
source = out / 'no-reference-update.c'
source.write_text(mutated, encoding='utf-8')
exe = out / ('no-reference-update' + suffix)
commands = []


def run(name, arguments):
    arguments = [str(arg) for arg in arguments]
    result = subprocess.run(arguments, cwd=root, capture_output=True, timeout=60)
    (out / (name + '.stdout')).write_bytes(result.stdout)
    (out / (name + '.stderr')).write_bytes(result.stderr)
    commands.append({'name': name, 'arguments': arguments, 'exit': result.returncode})
    (out / 'commands.json').write_text(json.dumps(commands, indent=2), encoding='utf-8')
    return result


result = run('build', ['gcc', '-std=c11', '-O2', '-Wall', '-Wextra', '-Werror', source, root / 'tests/references/harness.c', root / 'tests/references/record.c', '-o', exe])
if not (result.returncode == 0):
    raise AssertionError(result.stderr)
with (root / 'tests/references/cases.csv').open(encoding='utf-8') as stream:
    case = next(row for row in csv.DictReader(stream) if row['id'] == 'scalar_zero')
expected = case['trace'].replace(';', '\n') + '\n' + case['expect'] + '\n'
control = run('control', [matrix / ('gcc-c11-O2/hosted' + suffix), case['function'], case['value']])
mutation = run('mutation', [exe, case['function'], case['value']])
if not (control.returncode == 0 and not control.stderr and control.stdout.decode().replace('\r\n', '\n') == expected):
    raise AssertionError('Reference validation failed')
if not (mutation.returncode == 0 and not mutation.stderr):
    raise AssertionError('Reference validation failed')
if not (mutation.stdout.decode().replace('\r\n', '\n') != expected):
    raise AssertionError('Reference validation failed')
(out / 'result.json').write_text(json.dumps({'matrix_log': str(matrix), 'expected': expected, 'actual': mutation.stdout.decode(), 'mutant_detected': True}, indent=2), encoding='utf-8')
print(f'PASS negative control: original matches CSV; omitted reference update is detected; logs: {out}')
