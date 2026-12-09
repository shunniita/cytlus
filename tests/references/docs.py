"""Compile and execute the reference examples in LANGUAGE_SPEC.md."""
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys

support = Path(__file__).resolve().parents[1] / 'test_support'
sys.path.insert(0, str(support))
from cargo_artifact import cytlusc_executable

root = Path(__file__).resolve().parents[2]
suffix = '.exe' if os.name == 'nt' else ''
document = root / 'docs/LANGUAGE_SPEC.md'
out = root / 'target/test-logs/reference-docs' / datetime.now(timezone.utc).strftime('%Y%m%dT%H%M%S%fZ')
out.mkdir(parents=True)
text = document.read_text(encoding='utf-8')
section = text.split('### 関数引数の参照\n', 1)[1].split('### 外部C関数の呼び出し', 1)[0]
blocks = re.findall(r'```cytlus\n(.*?)```', section, re.S)
if not (len(blocks) == 3):
    raise AssertionError('Expected one accepted and two rejected reference examples')
results = []


def run(name, arguments, timeout=60):
    arguments = [str(arg) for arg in arguments]
    result = subprocess.run(arguments, cwd=root, capture_output=True, timeout=timeout)
    (out / (name + '.stdout')).write_bytes(result.stdout)
    (out / (name + '.stderr')).write_bytes(result.stderr)
    results.append({'name': name, 'arguments': arguments, 'exit': result.returncode})
    (out / 'commands.json').write_text(json.dumps(results, indent=2), encoding='utf-8')
    return result


build = run('cargo-build', ['cargo', 'build', '--quiet', '--message-format=json-render-diagnostics'], timeout=180)
if build.returncode != 0:
    raise AssertionError(f'cargo build failed: {build.stderr!r}')
try:
    compiler = cytlusc_executable(build.stdout)
except ValueError as error:
    raise AssertionError(str(error)) from error
hashes = {}
for path in (Path(__file__).resolve(), support / 'cargo_artifact.py', compiler, document):
    key = path.relative_to(root) if path.is_relative_to(root) else path
    hashes[str(key)] = hashlib.sha256(path.read_bytes()).hexdigest()
(out / 'input-hashes.json').write_text(json.dumps(hashes, indent=2), encoding='utf-8')

for index, block in enumerate(blocks):
    source = out / f'example-{index}.cyt'
    source.write_text(block, encoding='utf-8')
    result = run(f'transpile-{index}', [compiler, source])
    if index:
        if not (result.returncode != 0 and not result.stdout and result.stderr.count(b'error:') == 1):
            raise AssertionError(result.stderr)
    else:
        if not (result.returncode == 0 and not result.stderr):
            raise AssertionError(result.stderr)
        generated = source.with_suffix('.c')
        generated.write_bytes(result.stdout)
        for cc in ('gcc', 'clang'):
            exe = out / f'example-{index}-{cc}{suffix}'
            result = run(f'compile-{cc}', [cc, '-std=c11', '-Wall', '-Wextra', '-Werror', '-pedantic-errors', generated, '-o', exe])
            if not (result.returncode == 0):
                raise AssertionError(result.stderr)
            result = run(f'run-{cc}', [exe])
            if not (result.returncode == 0 and not result.stdout and not result.stderr):
                raise AssertionError('Reference validation failed')
(out / 'results.json').write_text(json.dumps({'accepted': 1, 'rejected': 2, 'commands': results}, indent=2), encoding='utf-8')
print(f'PASS docs: accepted example on gcc/clang; two rejections with one diagnostic and no C; logs: {out}')
