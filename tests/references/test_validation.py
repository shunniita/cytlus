"""Whole-script regression; real fixture I/O, mocked external compiler/processes."""
import contextlib
import csv
import hashlib
import io
import json
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

HERE = Path(__file__).resolve().parents[2]
DOC_CASES = ['success', 'block_count', 'cargo_exit', 'cargo_missing', 'cargo_ambiguous', 'accepted_exit', 'accepted_stderr',
             'gcc_build', 'clang_build', 'gcc_run_exit', 'gcc_run_stdout',
             'gcc_run_stderr', 'clang_run_exit', 'reject_exit', 'reject_stdout',
             'reject_no_diagnostic', 'reject_two_diagnostics']
NEG_CASES = ['success', 'matrix_failed', 'cases_hash', 'harness_hash', 'record_hash',
             'generated_hash', 'mutation_absent', 'mutation_duplicate', 'build_exit',
             'control_exit', 'control_stderr', 'control_stdout', 'mutation_exit',
             'mutation_stderr', 'mutation_not_detected']


def exercise(kind, scenario):
    with tempfile.TemporaryDirectory(prefix='cytlus-reference-regression-') as temp:
        root = Path(temp) / 'checkout'
        ref = root / 'tests/references'
        ref.mkdir(parents=True)
        for name in ('docs.py', 'negative.py', 'cases.csv', 'harness.c', 'record.c'):
            shutil.copyfile(HERE / 'tests/references' / name, ref / name)
        support = root / 'tests/test_support'
        support.mkdir()
        shutil.copyfile(HERE / 'tests/test_support/cargo_artifact.py', support / 'cargo_artifact.py')
        (root / 'docs').mkdir()
        shutil.copyfile(HERE / 'docs/LANGUAGE_SPEC.md', root / 'docs/LANGUAGE_SPEC.md')
        document = root / 'docs/LANGUAGE_SPEC.md'
        if scenario == 'block_count':
            document.write_text(document.read_text(encoding='utf-8').replace('```cytlus', '```ignored'), encoding='utf-8')
        compiler = Path(temp) / 'custom [build]' / ('cytlusc.exe' if os.name == 'nt' else 'cytlusc')
        compiler.parent.mkdir()
        compiler.write_bytes(b'mocked compiler identity')
        matrix = root / 'matrix'
        (matrix / 'generated').mkdir(parents=True)
        generated = matrix / 'generated/hosted.c'
        original = 'void add(i32 *p, i32 amount) {\n *p += amount;\n}\n'
        if scenario == 'mutation_absent':
            original = 'void unrelated(void) {}\n'
        if scenario == 'mutation_duplicate':
            original *= 2
        generated.write_text(original, encoding='utf-8')
        hashes = {'tests/references/' + name: hashlib.sha256((ref / name).read_bytes()).hexdigest()
                  for name in ('cases.csv', 'harness.c', 'record.c')}
        hashes['generated:hosted'] = hashlib.sha256(generated.read_bytes()).hexdigest()
        targets = {'cases_hash': 'tests/references/cases.csv', 'harness_hash': 'tests/references/harness.c',
                   'record_hash': 'tests/references/record.c', 'generated_hash': 'generated:hosted'}
        if scenario in targets:
            hashes[targets[scenario]] = '0' * 64
        (matrix / 'input-hashes.json').write_text(json.dumps(hashes), encoding='utf-8')
        (matrix / 'summary.json').write_text(json.dumps({'failed': int(scenario == 'matrix_failed')}), encoding='utf-8')
        with (ref / 'cases.csv').open(encoding='utf-8') as stream:
            case = next(row for row in csv.DictReader(stream) if row['id'] == 'scalar_zero')
        expected = (case['trace'].replace(';', '\n') + '\n' + case['expect'] + '\n').encode()
        calls = []

        def fake_run(arguments, **kwargs):
            arguments = [str(x) for x in arguments]
            calls.append(arguments)
            code, stdout, stderr = 0, b'', b''
            if kind == 'docs':
                executable = Path(arguments[0]).name
                if executable == 'cargo':
                    artifact = {'reason': 'compiler-artifact', 'target': {'name': 'cytlusc', 'kind': ['bin']},
                                'executable': str(compiler)}
                    count = {'cargo_missing': 0, 'cargo_ambiguous': 2}.get(scenario, 1)
                    other_targets = [
                        {**artifact, 'target': {'name': 'other', 'kind': ['bin']}},
                        {**artifact, 'target': {'name': 'cytlusc', 'kind': ['example']}},
                        {**artifact, 'executable': None},
                    ]
                    records = other_targets + [artifact] * count + [{'reason': 'build-finished'}]
                    stdout = b'\n'.join(json.dumps(record).encode() for record in records)
                    code = int(scenario == 'cargo_exit')
                elif Path(arguments[0]) == compiler:
                    index = int(Path(arguments[1]).stem.split('-')[-1])
                    if index == 0:
                        stdout = b'int main(void) { return 0; }\n'
                        if scenario == 'accepted_exit': code = 1
                        if scenario == 'accepted_stderr': stderr = b'warning'
                    else:
                        code, stderr = 1, b'error: rejected\n'
                        if scenario == 'reject_exit': code = 0
                        if scenario == 'reject_stdout': stdout = b'invalid C'
                        if scenario == 'reject_no_diagnostic': stderr = b''
                        if scenario == 'reject_two_diagnostics': stderr *= 2
                elif executable in ('gcc', 'clang'):
                    if scenario == executable + '_build': code = 1
                else:
                    cc = 'gcc' if 'gcc' in executable else 'clang'
                    if scenario == cc + '_run_exit': code = 1
                    if scenario == cc + '_run_stdout': stdout = b'unexpected'
                    if scenario == cc + '_run_stderr': stderr = b'unexpected'
            else:
                if arguments[0] == 'gcc':
                    if scenario == 'build_exit': code = 1
                elif 'gcc-c11-O2' in arguments[0]:
                    stdout = expected
                    if scenario == 'control_exit': code = 1
                    if scenario == 'control_stderr': stderr = b'unexpected'
                    if scenario == 'control_stdout': stdout = b'wrong'
                else:
                    stdout = b'mutated output\n'
                    if scenario == 'mutation_exit': code = 1
                    if scenario == 'mutation_stderr': stderr = b'unexpected'
                    if scenario == 'mutation_not_detected': stdout = expected
            return subprocess.CompletedProcess(arguments, code, stdout, stderr)

        capture = io.StringIO()
        error = None
        script = ref / (kind + '.py')
        argv = [str(script)] + (['--matrix-log', str(matrix)] if kind == 'negative' else [])
        with patch('subprocess.run', side_effect=fake_run), patch.object(sys, 'argv', argv), contextlib.redirect_stdout(capture):
            try:
                runpy.run_path(str(script), run_name='__main__')
            except BaseException as caught:
                error = caught
        logs = list((root / 'target/test-logs').glob('**/result*.json'))
        check = unittest.TestCase()
        if scenario == 'success':
            check.assertIsNone(error, repr(error))
            check.assertIn('PASS ', capture.getvalue())
            check.assertEqual(len(logs), 1)
            check.assertEqual(len(calls), 8 if kind == 'docs' else 3)
            result = json.loads(logs[0].read_text(encoding='utf-8'))
            if kind == 'docs':
                check.assertEqual(calls[0], ['cargo', 'build', '--quiet', '--message-format=json-render-diagnostics'])
                check.assertEqual(sum(Path(args[0]) == compiler for args in calls), 3)
                inputs = json.loads((logs[0].parent / 'input-hashes.json').read_text(encoding='utf-8'))
                check.assertEqual(inputs[str(compiler)], hashlib.sha256(compiler.read_bytes()).hexdigest())
                check.assertEqual((result['accepted'], result['rejected']), (1, 2))
            else:
                check.assertIs(result['mutant_detected'], True)
        else:
            check.assertIsInstance(error, AssertionError, repr(error))
            check.assertNotIn('PASS ', capture.getvalue())
            check.assertEqual(logs, [], 'failure wrote success result')
            if scenario.startswith('cargo_'):
                check.assertEqual(len(calls), 1, 'Cargo failure must precede transpilation')


class Regression(unittest.TestCase):
    def test_whole_scripts(self):
        for kind, scenarios in (('docs', DOC_CASES), ('negative', NEG_CASES)):
            for scenario in scenarios:
                with self.subTest(kind=kind, scenario=scenario):
                    exercise(kind, scenario)


if __name__ == '__main__':
    if '--child' in sys.argv:
        sys.argv.remove('--child')
        unittest.main()
    else:
        total = len(DOC_CASES) + len(NEG_CASES)
        for label, flags, optimize in [('normal', [], None), ('-O', ['-O'], None), ('PYTHONOPTIMIZE=1', [], '1')]:
            env = os.environ.copy()
            env.pop('PYTHONOPTIMIZE', None)
            if optimize: env['PYTHONOPTIMIZE'] = optimize
            result = subprocess.run([sys.executable, *flags, str(Path(__file__).resolve()), '--child'], env=env, capture_output=True, text=True)
            print(f'{label}: {total} whole-script scenarios; exit={result.returncode}', flush=True)
            print(result.stdout + result.stderr, end='', flush=True)
            if result.returncode: raise SystemExit(result.returncode)
        print(f'PASS: {total * 3} whole-script scenarios (external processes mocked)')
