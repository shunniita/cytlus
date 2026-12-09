"""Regression checks for the move validation scripts."""
import json
from pathlib import Path
import runpy
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch


def copy_validator(root, name):
    path = root / 'tests/moves' / name
    path.parent.mkdir(parents=True)
    shutil.copyfile(Path(__file__).with_name(name), path)
    support = root / 'tests/test_support'
    support.mkdir()
    shutil.copyfile(Path(__file__).resolve().parents[1] / 'test_support/cargo_artifact.py', support / 'cargo_artifact.py')
    return path


class MoveValidation(unittest.TestCase):
    def check_rejection(self, root, script, arguments, message):
        path = copy_validator(root, script)
        result = subprocess.run([sys.executable, '-O', path, *arguments],
                                cwd=root, capture_output=True, text=True, timeout=30)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(message, result.stderr)
        self.assertNotIn('PASS', result.stdout)

    def test_missing_examples_are_rejected(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            guide = root / 'guide.md'
            guide.write_text('## move型\n\n## 配列\n', encoding='utf-8')
            self.check_rejection(root, 'docs.py', ['--document', guide], 'expected 12 uniquely named move examples')

    def test_failed_matrix_is_rejected(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / 'input-hashes.json').write_text('{}')
            (root / 'summary.json').write_text('{"failed": 1}')
            self.check_rejection(root, 'negative.py', ['--matrix-log', root], 'negative controls require a passing move matrix')

    def test_docs_require_a_unique_cargo_binary(self):
        document = Path(__file__).resolve().parents[2] / 'docs/LANGUAGE_SPEC.md'
        with tempfile.TemporaryDirectory() as temp:
            script = copy_validator(Path(temp), 'docs.py')
            argv = [str(script), '--document', str(document)]
            record = {'reason': 'compiler-artifact', 'target': {'name': 'cytlusc', 'kind': ['bin']},
                      'executable': str(Path(temp) / 'cytlusc')}
            for count in (0, 2):
                with self.subTest(count=count):
                    output = (json.dumps(record) + '\n').encode() * count
                    result = subprocess.CompletedProcess(['cargo'], 0, stdout=output, stderr=b'')
                    with patch.object(sys, 'argv', argv), patch('subprocess.run', return_value=result) as run:
                        with self.assertRaisesRegex(ValueError, f'expected one cytlusc executable from Cargo, found {count}'):
                            runpy.run_path(str(script), run_name='__main__')
                    self.assertEqual(run.call_count, 1)


if __name__ == '__main__':
    unittest.main()
