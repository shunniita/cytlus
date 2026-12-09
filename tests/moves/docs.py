"""Compile and execute the move examples extracted from LANGUAGE_SPEC.md."""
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
out = root / 'target/test-logs/move-docs' / datetime.now(timezone.utc).strftime('%Y%m%dT%H%M%S%fZ')
out.mkdir(parents=True)
accepted = {'ownership': '', 'borrowing': '', 'control': '', 'deferred': '7\n900\n102\n'}
rejected = {
    'attribute-error': ('`]` after `move`', '(1)', 0),
    'implicit-error': ('use of moved value', 'first.handle.n', 0),
    'return-error': ('use of moved value', 'return x', 7),
    'immutable-error': ('cannot assign to immutable variable `x`', 'x = Handle', 0),
    'reference-error': ('cannot move a value through a reference parameter', 'return x', 7),
    'branch-error': ('use of moved value', 'x.n', 0),
    'loop-error': ('use of moved value', 'consume(x)', 8),
    'defer-error': ('cannot move a value protected by defer', 'consume(x)', 8),
}
section = re.split(r'^## ', document.read_text(encoding='utf-8').split('## move型\n', 1)[1], maxsplit=1, flags=re.M)[0]
blocks = re.findall(r'<!-- move-example: ([a-z-]+) -->\n```cytlus\n(.*?)```', section, re.S)
names = [name for name, _ in blocks]
require(len(names) == len(set(names)) == section.count('```cytlus\n') == 12,
        'expected 12 uniquely named move examples')
require(set(names) == accepted.keys() | rejected.keys(), 'unexpected move example names')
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
          root / 'tests/moves/record.c', root / 'tests/freestanding/handler.c', *tools.values()]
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
            message, needle, offset = rejected[name]
            position = block.rfind(needle)
            require(position >= 0, f'{prefix}: missing diagnostic location {needle!r}')
            before = block[:position + offset]
            line = before.count('\n') + 1
            column = len(before.rsplit('\n', 1)[-1]) + 1
            diagnostic = transpile.stderr.decode('utf-8')
            require(transpile.returncode == 1 and not transpile.stdout, f'{prefix}: expected rejection without generated C')
            require(diagnostic.count('error:') == 1 and message in diagnostic, f'{prefix}: unexpected diagnostic: {diagnostic}')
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
            helper = root / 'tests/moves/record.c'
            if profile == 'freestanding':
                source_to_link = out / (label + '.o')
                compiled = run(label + '-object', [executable, *flags, '-ffreestanding', '-fno-builtin', '-c', generated, '-o', source_to_link])
                require(compiled.returncode == 0 and not compiled.stderr, f'{label}: compile failed: {compiled.stderr!r}')
                helper = root / 'tests/freestanding/handler.c'
            program = out / (label + suffix)
            built = run(label + '-link', [executable, *flags, source_to_link, helper, '-o', program])
            require(built.returncode == 0 and not built.stderr, f'{label}: link failed: {built.stderr!r}')
            result = run(label + '-run', [program])
            require(result.returncode == 0 and not result.stderr, f'{label}: run failed: {result.stderr!r}')
            require(result.stdout.replace(b'\r\n', b'\n').decode() == accepted[name], f'{label}: unexpected stdout')
            results.append({'example': name, 'profile': profile, 'compiler': cc, 'executed': True})
(out / 'results.json').write_text(json.dumps({'accepted_examples': len(accepted), 'rejected_examples': len(rejected), 'results': results, 'commands': commands}, indent=2), encoding='utf-8')
print(f'PASS move docs: 4 accepted examples, 16 executions; 8 rejected examples in both profiles; logs: {out}')
