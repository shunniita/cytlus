"""Execute the complete tagged-union documentation examples with fixed oracles."""
from datetime import datetime, timezone
import csv
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import uuid

ROOT = Path(__file__).resolve().parents[2]
TEST_SUPPORT = ROOT / 'tests/test_support'
sys.path.insert(0, str(TEST_SUPPORT))
from cargo_artifact import cytlusc_executable

ACCEPTED_COUNT = 20
REJECTED_COUNT = 26


def require(condition, message):
    # An explicit raise remains active with Python -O and -OO.
    if not condition:
        raise ValueError(message)


def check_coverage(examples):
    coverage_path = ROOT / 'tests/tagged_unions/coverage.json'
    coverage = json.loads(coverage_path.read_text(encoding='utf-8'))
    expected = {f'{section}.{criterion}' for section, count in enumerate([6, 5, 6, 5, 7, 7, 5, 5, 7, 5], 1) for criterion in range(1, count + 1)}
    require(set(coverage) == expected, 'coverage must map all original 58 criterion IDs')
    with (ROOT / 'tests/tagged_unions/cases.csv').open(encoding='utf-8') as stream:
        case_ids = {row['id'] for row in csv.DictReader(stream)}
    example_ids = {example['id'] for example in examples}
    for identity, entry in coverage.items():
        require(isinstance(entry['checks'], list) and entry['checks'], identity + ': no verification entry')
        for check in entry['checks']:
            name, _, symbol = check.partition('::')
            path = (ROOT / name).resolve()
            require(path.is_relative_to(ROOT) and path.is_file(), identity + ': missing verification path')
            if symbol:
                require(re.search(r'\bfn\s+' + re.escape(symbol) + r'\b', path.read_text(encoding='utf-8')) is not None, identity + ': missing test function')
        require(set(entry['matrix_cases']) <= case_ids, identity + ': unknown matrix case')
        require(set(entry['document_examples']) <= example_ids, identity + ': unknown documentation example')
        require(type(entry['final_integration_pending']) is bool, identity + ': invalid integration status')
    acceptance = ROOT / '.kiro/specs/tagged-unions/acceptance-tests.md'
    table_ids = re.findall(r'^\| (\d+\.\d+) \|', acceptance.read_text(encoding='utf-8'), re.M)
    require(len(table_ids) == 58 and set(table_ids) == expected, 'acceptance table IDs differ')
    table_rows = [line for line in acceptance.read_text(encoding='utf-8').splitlines() if re.match(r'^\| \d+\.\d+ \|', line)]
    require(all(len(row.split('|')) == 8 for row in table_rows), 'acceptance table column mismatch')
    requirements = ROOT / '.kiro/specs/tagged-unions/requirements.md'
    require(hashlib.sha256(requirements.read_bytes().replace(b'\r\n', b'\n')).hexdigest() == '6680bbcaca6fe9857b127297625079e993275c90c615cc4481820b5f88eac643', 'requirements revision changed')
    return [coverage_path, acceptance, requirements]


def check_examples():
    out = ROOT / 'target/test-logs/tagged-unions' / ('docs-' + datetime.now(timezone.utc).strftime('%Y%m%dT%H%M%S%fZ') + '-' + uuid.uuid4().hex)
    out.mkdir(parents=True)
    commands = []
    try:
        manifest_path = ROOT / 'tests/tagged_unions/examples.json'
        manifest = json.loads(manifest_path.read_text(encoding='utf-8'))
        document = (ROOT / manifest['document']).resolve()
        require(document.is_relative_to(ROOT), 'document outside repository')
        pattern = re.compile(r'<!-- tu-example: ([a-z0-9_]+) -->\s*```cytlus\n(.*?)```', re.S)
        guide = document.read_text(encoding='utf-8')
        language = (ROOT / 'docs/LANGUAGE_SPEC.md').read_text(encoding='utf-8')
        unit_section = language.split('## Unit の値と返却\n', 1)[1].split('\n## ', 1)[0]
        found = pattern.findall(guide) + pattern.findall(unit_section)
        require(len(found) == len(re.findall(r'^```cytlus$', guide + '\n' + unit_section, re.M)), 'unmarked documentation example')
        require(len(found) == guide.count('<!-- tu-example:') + language.count('<!-- tu-example:'), 'orphan example marker')
        blocks = dict(found)
        require(len(found) == len(blocks), 'duplicate documentation block')
        examples = manifest['examples']
        example_count = ACCEPTED_COUNT + REJECTED_COUNT
        require(len(examples) == len({e['id'] for e in examples}) == example_count, f'expected {example_count} distinct example oracles')
        require(sum(e['mode'] == 'accepted' for e in examples) == ACCEPTED_COUNT, f'expected {ACCEPTED_COUNT} accepted examples')
        require(sum(e['mode'] == 'rejected' for e in examples) == REJECTED_COUNT, f'expected {REJECTED_COUNT} rejected examples')
        require(set(manifest['support_blocks']) == set(blocks) - {e['id'] for e in examples}, 'invalid support block inventory')
        used = {block for example in examples for block in example['files'].values()}
        require(set(blocks) == used, 'missing or untested documentation block')
        coverage = check_coverage(examples)

        def run(name, arguments, timeout=60):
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

        code, stdout, stderr = run('cargo-build', ['cargo', 'build', '--quiet', '--message-format=json-render-diagnostics'], timeout=180)
        require(code == 0, f'cargo build failed: {stderr!r}')
        compiler = cytlusc_executable(stdout)
        inputs = [Path(__file__).resolve(), TEST_SUPPORT / 'cargo_artifact.py', manifest_path, document, compiler,
                  ROOT / 'docs/LANGUAGE_SPEC.md', ROOT / 'tests/tagged_unions/cases.csv', *coverage]
        hashes = {}
        for path in inputs:
            key = path.relative_to(ROOT) if path.is_relative_to(ROOT) else path
            hashes[str(key)] = hashlib.sha256(path.read_bytes()).hexdigest()
        (out / 'input-hashes.json').write_text(json.dumps(hashes, indent=2), encoding='utf-8')

        observations = []
        for example in examples:
            identity = example['id']
            require(re.fullmatch(r'[a-z0-9_]+', identity) is not None, 'unsafe example id')
            require(example['files'].get('main.cyt') == identity, 'entry block does not match example identity')
            directory = out / identity
            directory.mkdir()
            for name, block in example['files'].items():
                require(re.fullmatch(r'[a-z0-9_]+\.cyt', name) is not None, 'unsafe example filename')
                (directory / name).write_text(blocks[block], encoding='utf-8')
            source = directory / 'main.cyt'
            require(source.is_file(), identity + ': missing entry source')
            code, stdout, stderr = run(identity + '-transpile', [compiler, source])
            if example['mode'] == 'rejected':
                require(code != 0 and not stdout and stderr.count(b'error:') == 1, identity + ': expected one diagnostic and no C')
                require(str(source).encode() in stderr and re.search(rb':\d+:\d+', stderr) is not None, identity + ': missing source position')
                message = example.get('message')
                require(isinstance(message, str) and message.strip(), identity + ': missing expected diagnostic text')
                error_line = next(line for line in stderr.splitlines() if b'error:' in line)
                require(message.encode('utf-8') in error_line.partition(b'error:')[2],
                        f'{identity}: expected diagnostic text {message!r} in {error_line.decode("utf-8", errors="replace")!r}')
                if 'position' in example:
                    require(code == 1 and error_line == ('error: ' + message).encode(), identity + ': unexpected diagnostic')
                    require(f" --> {source}:{example['position']}".encode() in stderr.splitlines(), identity + ': wrong span')
                observations.append({'id': identity, 'rejected': True})
                continue
            require(code == 0 and stdout and not stderr, identity + ': accepted example rejected')
            require(type(example['exit']) is int and 0 <= example['exit'] <= 255, identity + ': invalid fixed exit oracle')
            generated = directory / 'program.c'
            generated.write_bytes(stdout)
            for cc in ['gcc', 'clang']:
                executable = directory / (cc + ('.exe' if os.name == 'nt' else ''))
                code, _, stderr = run(identity + '-build-' + cc, [cc, '-std=c11', '-O2', '-Wall', '-Wextra', '-Werror', '-pedantic-errors', generated, '-o', executable])
                require(code == 0 and not stderr, identity + ': C build failed')
                code, stdout, stderr = run(identity + '-run-' + cc, [executable])
                require(code == example['exit'] and not stdout and not stderr, identity + ': runtime oracle mismatch')
            observations.append({'id': identity, 'accepted': True, 'exit': example['exit']})
        for key, digest in hashes.items():
            require(hashlib.sha256((ROOT / key).read_bytes()).hexdigest() == digest, 'input changed during documentation validation: ' + key)
        (out / 'results.json').write_text(json.dumps({'accepted': ACCEPTED_COUNT, 'rejected': REJECTED_COUNT, 'observations': observations, 'commands': commands}, indent=2), encoding='utf-8')
        print(f'PASS tagged-unions docs: accepted={ACCEPTED_COUNT} rejected={REJECTED_COUNT} commands={len(commands)} logs={out}')
        return 0
    except Exception as error:
        (out / 'failure.json').write_text(json.dumps({'failed': True, 'error': str(error), 'commands': commands}, indent=2), encoding='utf-8')
        print(f'FAIL tagged-unions docs: {error}; logs={out}', file=sys.stderr)
        return 1


if __name__ == '__main__':
    raise SystemExit(check_examples())
