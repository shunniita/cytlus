"""Compile and execute the compound-assignment examples extracted from LANGUAGE_SPEC.md."""
import argparse
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

support = Path(__file__).resolve().parents[1] / 'test_support'
sys.path.insert(0, str(support))
from cargo_artifact import cytlusc_executable


def require(condition, message):
    if not condition:
        raise ValueError(message)


root = Path(__file__).resolve().parents[2]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--document', type=Path, default=root / 'docs/LANGUAGE_SPEC.md')
document = parser.parse_args().document.resolve()
suffix = '.exe' if os.name == 'nt' else ''
out = root / 'target/test-logs/compound-assignment-docs' / datetime.now(timezone.utc).strftime('%Y%m%dT%H%M%S%fZ')
out.mkdir(parents=True, exist_ok=True)

accepted = {
    'compound-assignment-accepted': '',
}
rejected = {
    'compound-assignment-comparison': ('x += 1', 0),
    'compound-assignment-immutable-local': ('x += 1;', 0),
    'compound-assignment-non-place': ('(1) += 1;', 1),
    'compound-assignment-whitespace': ('x + = 1;', 4),
    'compound-assignment-unsupported-inc': ('x++;', 2),
    'compound-assignment-unsupported-logical': ('b &&= true;', 4),
    'compound-assignment-value-position': ('(x += 1)', 1),
    'compound-assignment-tuple': ('t.0 += 1;', 0),
    'compound-assignment-div-zero': ('x /= 0;', 5),
    'compound-assignment-shift-out-of-range': ('x <<= 32;', 6),
    'compound-assignment-type-mismatch': ('x += 1u8;', 2),
}

text = document.read_text(encoding='utf-8')
section = text.split('### 複合代入\n', 1)[1].split('## 制御フロー\n', 1)[0]
blocks = re.findall(r'<!-- compound-assignment-example: ([a-z0-9-]+) -->\n```cytlus\n(.*?)```', section, re.S)
names = [name for name, _ in blocks]
require(len(names) == len(set(names)) == section.count('<!-- compound-assignment-example:'),
        'expected uniquely named compound-assignment examples matching markers')
require(set(names) == accepted.keys() | rejected.keys(), 'unexpected compound-assignment example names')

# Extract expected diagnostics for rejected examples directly from the doc
doc_diagnostics = {}
for name in rejected:
    match = re.search(
        r'<!-- compound-assignment-example: ' + re.escape(name) + r' -->\s*```cytlus\n.*?\n```\s*```text\n(.*?)\n```',
        section,
        re.S,
    )
    require(match is not None, f'{name}: missing expected diagnostic text in documentation')
    doc_diagnostics[name] = match.group(1).strip()

(out / 'environment.json').write_text(json.dumps({'python': sys.version, 'executable': sys.executable, 'path': os.environ.get('PATH'), 'cwd': str(root)}, indent=2), encoding='utf-8')
commands = []


def run(name, arguments, timeout=60):
    arguments = [str(arg) for arg in arguments]
    result = subprocess.run(arguments, cwd=root, capture_output=True, timeout=timeout)
    (out / (name + '.stdout')).write_bytes(result.stdout)
    (out / (name + '.stderr')).write_bytes(result.stderr)
    commands.append({'name': name, 'arguments': arguments, 'working_directory': str(root), 'exit': result.returncode})
    (out / 'commands.json').write_text(json.dumps(commands, indent=2), encoding='utf-8')
    return result


build = run('cargo-build', ['cargo', 'build', '--quiet', '--message-format=json-render-diagnostics'], timeout=180)
require(build.returncode == 0, f'cargo build failed: {build.stderr!r}')
compiler = cytlusc_executable(build.stdout)
tools = {name: Path(shutil.which(name) or name).resolve() for name in ('gcc', 'clang')}
inputs = [Path(__file__).resolve(), support / 'cargo_artifact.py', compiler, document,
          root / 'tests/freestanding/handler.c', *tools.values()]
(out / 'input-hashes.json').write_text(json.dumps({str(p): hashlib.sha256(p.read_bytes()).hexdigest() for p in inputs}, indent=2), encoding='utf-8')

for name, executable in tools.items():
    version = run(name + '-version', [executable, '--version'])
    require(version.returncode == 0 and not version.stderr, f'{name} --version failed: {version.stderr!r}')

results = []
for name, block in blocks:
    source = out / (name + '.cyt')
    source.write_text(block, encoding='utf-8', newline='\n')
    for profile in ('hosted', 'freestanding'):
        prefix = name + '-' + profile
        args = ['--freestanding'] if profile == 'freestanding' else []
        transpile = run(prefix + '-transpile', [compiler, *args, source])
        if name in rejected:
            needle, offset = rejected[name]
            expected_diagnostic = doc_diagnostics[name]
            position = block.rfind(needle)
            require(position >= 0, f'{prefix}: missing diagnostic location {needle!r}')
            before = block[:position + offset]
            line = before.count('\n') + 1
            column = len(before.rsplit('\n', 1)[-1]) + 1
            diagnostic = transpile.stderr.decode('utf-8')
            require(transpile.returncode == 1 and not transpile.stdout, f'{prefix}: expected rejection without generated C')
            require(diagnostic.count('error:') == 1, f'{prefix}: expected exactly 1 error: {diagnostic}')
            require(expected_diagnostic in diagnostic,
                    f'{prefix}: expected doc diagnostic {expected_diagnostic!r} in compiler output {diagnostic!r}')
            require(f'{source}:{line}:{column}\n' in diagnostic, f'{prefix}: unexpected diagnostic location: {diagnostic}')
            results.append({'example': name, 'profile': profile, 'rejected': True, 'line': line, 'column': column})
            continue
        require(transpile.returncode == 0 and not transpile.stderr, f'{prefix}: transpilation failed: {transpile.stderr!r}')
        generated = out / (prefix + '.c')
        generated.write_bytes(transpile.stdout)
        for cc, executable in tools.items():
            label = prefix + '-' + cc
            flags = ['-std=c11', '-Wall', '-Wextra', '-Werror', '-pedantic-errors']
            source_to_link = generated
            helper_args = []
            if profile == 'freestanding':
                source_to_link = out / (label + '.o')
                compiled = run(label + '-object', [executable, *flags, '-ffreestanding', '-fno-builtin', '-c', generated, '-o', source_to_link])
                require(compiled.returncode == 0 and not compiled.stderr, f'{label}: compile failed: {compiled.stderr!r}')
                helper_args = [root / 'tests/freestanding/handler.c']
            program = out / (label + suffix)
            built = run(label + '-link', [executable, *flags, source_to_link, *helper_args, '-o', program])
            require(built.returncode == 0 and not built.stderr, f'{label}: link failed: {built.stderr!r}')
            result = run(label + '-run', [program])
            require(result.returncode == 0 and not result.stderr, f'{label}: run failed: {result.stderr!r}')
            require(result.stdout.replace(b'\r\n', b'\n').decode() == accepted[name], f'{label}: unexpected stdout')
            results.append({'example': name, 'profile': profile, 'compiler': cc, 'executed': True})

(out / 'results.json').write_text(json.dumps({'accepted_examples': len(accepted), 'rejected_examples': len(rejected), 'results': results, 'commands': commands}, indent=2), encoding='utf-8')
print(f'PASS compound-assignment docs: {len(accepted)} accepted example, {len(accepted) * 4} executions; {len(rejected)} rejected examples in both profiles; logs: {out}')
