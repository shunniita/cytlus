"""Run generic guide examples with fixed source and runtime oracles."""
import argparse
from collections import Counter
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import uuid

ROOT = Path(__file__).resolve().parents[2]
TEST_SUPPORT = ROOT / 'tests/test_support'
sys.path.insert(0, str(TEST_SUPPORT))
from cargo_artifact import cytlusc_executable
GUIDE = ROOT / 'docs/GENERIC_TYPES.md'
MANIFEST = ROOT / 'tests/generic_types/examples.json'
ACCEPTANCE = ROOT / '.kiro/specs/generic-named-types/acceptance-tests.md'
REQUIREMENTS = ROOT / '.kiro/specs/generic-named-types/requirements.md'


def require(condition, message):
    if not condition:
        raise ValueError(message)


def check_requirements(path=None, digest='da749b781eb2529531136eeef29412167cefec2782c096da1e1d74862881f8c7'):
    path = path or REQUIREMENTS
    require(hashlib.sha256(path.read_bytes().replace(b'\r\n', b'\n')).hexdigest() == digest, 'requirements revision changed')


def check_inventory(document, examples):
    found = re.findall(r'<!-- gt-example: ([a-z0-9_-]+) -->\s*```cytlus\n(.*?)^```[ \t]*$', document, re.S | re.M)
    blocks = dict(found)
    require(len(found) == len(blocks), 'duplicate documentation block')
    fences = re.findall(r'^[ \t]*(?:>[ \t]*|(?:[-+*]|[0-9]{1,9}[.)])[ \t]+)*'
                        r'(?:`{3,}|~{3,})[ \t]*cytlus\b[^\n]*$', document, re.M)
    require(len(found) == len(fences), 'unmarked Cytlus block')
    require(len(found) == document.count('<!-- gt-example:'), 'orphan or relabelled example marker')
    require(isinstance(examples, list) and examples, 'empty example inventory')
    identities, used = [], []
    for example in examples:
        identity = example['id']
        identities.append(identity)
        require(re.fullmatch(r'[a-z0-9_-]+', identity) is not None, 'unsafe example id')
        files = example['files']
        require(isinstance(files, dict) and files.get('main.cyt') == identity, identity + ': missing entry block')
        require(all(re.fullmatch(r'[a-z0-9_]+\.cyt', name) for name in files), 'unsafe example filename')
        used.extend(files.values())
        mode = example['mode']
        if mode == 'accepted':
            require(set(example) <= {'id', 'files', 'mode', 'exit', 'stdout', 'c_support'}, 'unknown accepted oracle field')
            require(type(example['exit']) is int and 0 <= example['exit'] <= 255, 'invalid fixed exit')
            require(isinstance(example['stdout'], str), 'invalid fixed stdout')
            require(type(example.get('c_support', False)) is bool, 'invalid C support flag')
        else:
            require(mode == 'rejected' and set(example) == {'id', 'files', 'mode', 'diagnostics'}, 'invalid rejection mode/oracle')
            diagnostics = example['diagnostics']
            require(isinstance(diagnostics, list) and diagnostics, 'empty expected diagnostics')
            for name, line, column, reason in diagnostics:
                require(name in files and type(line) is int and line > 0 and type(column) is int and column > 0,
                        'invalid expected diagnostic position')
                require(isinstance(reason, str) and len(reason) >= 10, 'missing diagnostic reason')
    require(len(identities) == len(set(identities)), 'duplicate example oracle')
    require(Counter(used) == Counter({name: 1 for name in blocks}), 'every block must execute exactly once')
    return blocks


def check_coverage(table, counts=(5, 6, 6, 5, 6, 5, 5, 4)):
    expected = {f'{group}.{index}' for group, count in enumerate(counts, 1)
                for index in range(1, count + 1)}
    rows = re.findall(r'^\| (\d+\.\d+) \| (.*)$', table, re.M)
    require(len(rows) == len(expected) and {identity for identity, _ in rows} == expected,
            f'acceptance table must map all {len(expected)} criteria once')
    paths = set()
    for identity, row in rows:
        checks = re.findall(r'`([^`]+)::([a-zA-Z_][a-zA-Z_0-9]*)`', row)
        require(checks, identity + ': no runnable path and symbol')
        for name, symbol in checks:
            path = (ROOT / name).resolve()
            require(path.is_relative_to(ROOT) and path.is_file(), identity + ': missing verification path')
            source = path.read_text(encoding='utf-8')
            exists = symbol == 'script' and path.suffix == '.ps1' and source.strip()
            require(exists or re.search(r'\b(?:fn|def)\s+' + re.escape(symbol) + r'\s*\(', source) is not None,
                    identity + ': missing verification symbol ' + symbol)
            paths.add(path)
    return paths


def check_rejection(example, directory, code, stdout, stderr):
    require(code == 1 and not stdout, 'expected rejection exit 1 and no C')
    text = stderr.decode('utf-8').replace('\r\n', '\n')
    found = re.findall(r'^error: (.*)\n --> (.*):(\d+):(\d+)\n', text, re.M)
    actual = [(name, int(line), int(column), reason) for reason, name, line, column in found]
    def expand_paths(reason):
        return re.sub(r'@([a-z0-9_]+\.cyt)@', lambda match: str(directory / match[1]), reason)

    expected = [(str(directory / name), line, column, expand_paths(reason))
                for name, line, column, reason in example['diagnostics']]
    require(text.count('error:') == len(expected) and actual == expected, 'diagnostic file/line/column/reason mismatch: ' + repr(actual))


def check_runtime(example, code, stdout, stderr):
    require(code == example['exit'] and stdout.replace(b'\r\n', b'\n') == example['stdout'].encode() and not stderr,
            'fixed runtime exit/stdout/stderr mismatch')


def run_command(out, commands, name, arguments, timeout=60):
    args = [str(arg) for arg in arguments]
    record = {'name': name, 'arguments': args, 'working_directory': str(ROOT),
              'started_utc': datetime.now(timezone.utc).isoformat(), 'timeout_seconds': timeout}
    try:
        result = subprocess.run(args, cwd=ROOT, capture_output=True, timeout=timeout)
        stdout, stderr = result.stdout, result.stderr
        record.update(exit=result.returncode, timed_out=False, start_error=None)
    except subprocess.TimeoutExpired as error:
        stdout, stderr = error.stdout or b'', error.stderr or b''
        record.update(exit=None, timed_out=True, start_error=None)
    except OSError as error:
        stdout, stderr = b'', b''
        record.update(exit=None, timed_out=False, start_error=str(error))
    (out / (name + '.stdout')).write_bytes(stdout)
    (out / (name + '.stderr')).write_bytes(stderr)
    commands.append(record)
    (out / 'commands.json').write_text(json.dumps(commands, indent=2), encoding='utf-8')
    require(not record['timed_out'] and not record['start_error'], name + ': process did not complete')
    return record['exit'], stdout, stderr


def check_examples(generic_functions=False):
    suite = 'generic-functions' if generic_functions else 'generic-types'
    out = ROOT / 'target/test-logs' / suite / ('docs-' + datetime.now(timezone.utc).strftime('%Y%m%dT%H%M%S%fZ') + '-' + uuid.uuid4().hex)
    out.mkdir(parents=True)
    commands = []
    try:
        guide, manifest, acceptance, requirements = GUIDE, MANIFEST, ACCEPTANCE, REQUIREMENTS
        if generic_functions:
            guide = ROOT / 'docs/GENERIC_FUNCTIONS.md'
            manifest = ROOT / 'tests/generic_functions/examples.json'
            acceptance = ROOT / '.kiro/specs/generic-functions/acceptance-tests.md'
            requirements = acceptance.with_name('requirements.md')
            check_requirements(requirements, '0acdba0015139443f43a618177ed1b30271f8667d5a2f198541ed1d4b633bfa1')
            paths = check_coverage(acceptance.read_text(encoding='utf-8'), (4, 5, 6, 7, 3, 3, 4, 4, 6))
        else:
            check_requirements()
            paths = check_coverage(acceptance.read_text(encoding='utf-8'))
        document = guide.read_text(encoding='utf-8')
        examples = json.loads(manifest.read_text(encoding='utf-8'))
        blocks = check_inventory(document, examples)
        support = re.findall(r'^```c\n(.*?)^```[ \t]*$', document, re.S | re.M)
        support_count = 0 if generic_functions else 1
        require(len(support) == support_count and sum(example.get('c_support', False) for example in examples) == support_count,
                'C support inventory mismatch')
        code, stdout, stderr = run_command(out, commands, 'cargo-build',
                                           ['cargo', 'build', '--quiet', '--message-format=json-render-diagnostics'], timeout=180)
        require(code == 0, f'cargo build failed: {stderr!r}')
        compiler = cytlusc_executable(stdout)
        inputs = paths | {Path(__file__).resolve(), manifest, guide, acceptance, requirements, compiler,
                          ROOT / 'tests/generic_types/test_docs.py', TEST_SUPPORT / 'cargo_artifact.py'}
        inputs |= {ROOT / name for name in ['README.md', 'README.ja.md', 'docs/LANGUAGE_SPEC.md', 'docs/TAGGED_UNIONS.md',
                                           '.kiro/steering/tech.md', '.kiro/steering/product.md', '.kiro/steering/roadmap.md']}
        hashes = {}
        for path in sorted(inputs):
            key = path.relative_to(ROOT) if path.is_relative_to(ROOT) else path
            hashes[str(key)] = hashlib.sha256(path.read_bytes()).hexdigest()
        (out / 'input-hashes.json').write_text(json.dumps(hashes, indent=2), encoding='utf-8')
        code, _, _ = run_command(out, commands, 'revision', ['git', 'rev-parse', 'HEAD'])
        require(code == 0, 'revision query failed')
        toolchains = {}
        for cc in ['gcc', 'clang']:
            executable = shutil.which(cc)
            require(executable is not None, cc + ': executable missing')
            toolchains[executable] = hashlib.sha256(Path(executable).read_bytes()).hexdigest()
            code, _, _ = run_command(out, commands, cc + '-version', [executable, '--version'])
            require(code == 0, cc + ': version query failed')
        (out / 'toolchain-hashes.json').write_text(json.dumps(toolchains, indent=2), encoding='utf-8')
        observations = []
        for example in examples:
            identity = example['id']
            directory = out / identity
            directory.mkdir()
            for name, block in example['files'].items():
                (directory / name).write_text(blocks[block], encoding='utf-8')
            code, stdout, stderr = run_command(out, commands, identity + '-transpile', [compiler, directory / 'main.cyt'])
            if example['mode'] == 'rejected':
                check_rejection(example, directory, code, stdout, stderr)
            else:
                require(code == 0 and stdout and not stderr, identity + ': accepted example rejected: ' + stderr.decode('utf-8'))
                generated = directory / 'program.c'
                generated.write_bytes(stdout)
                c_sources = [generated]
                if example.get('c_support', False):
                    helper = directory / 'record.c'
                    helper.write_text(support[0], encoding='utf-8')
                    c_sources.append(helper)
                for cc in ['gcc', 'clang']:
                    executable = directory / (cc + ('.exe' if os.name == 'nt' else ''))
                    code, _, stderr = run_command(out, commands, identity + '-build-' + cc,
                                                  [cc, '-std=c11', '-O2', '-Wall', '-Wextra', '-Werror', '-pedantic-errors', *c_sources, '-o', executable])
                    require(code == 0 and not stderr, identity + ': C build failed')
                    code, stdout, stderr = run_command(out, commands, identity + '-run-' + cc, [executable])
                    check_runtime(example, code, stdout, stderr)
            observations.append({'id': identity, 'mode': example['mode'], 'oracle': example})
        for key, digest in hashes.items():
            require(hashlib.sha256((ROOT / key).read_bytes()).hexdigest() == digest, 'input changed during validation: ' + key)
        for path, digest in toolchains.items():
            require(hashlib.sha256(Path(path).read_bytes()).hexdigest() == digest, 'C toolchain changed during validation')
        result = {'complete': True, 'blocks': len(blocks), 'accepted': sum(e['mode'] == 'accepted' for e in examples),
                  'rejected': sum(e['mode'] == 'rejected' for e in examples), 'observations': observations, 'commands': commands}
        (out / 'results.json').write_text(json.dumps(result, indent=2), encoding='utf-8')
        print(f'PASS {suite} docs: accepted={result["accepted"]} rejected={result["rejected"]} blocks={len(blocks)} commands={len(commands)} logs={out}')
        return 0
    except Exception as error:
        (out / 'failure.json').write_text(json.dumps({'failed': True, 'error': str(error), 'commands': commands}, indent=2), encoding='utf-8')
        print(f'FAIL {suite} docs: {error}; logs={out}', file=sys.stderr)
        return 1


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--generic-functions', action='store_true')
    raise SystemExit(check_examples(parser.parse_args().generic_functions))
