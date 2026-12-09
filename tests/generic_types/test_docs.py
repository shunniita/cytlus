"""Negative controls for documentation inventory and fixed observations."""
import copy
import subprocess
import tempfile
import unittest
from unittest.mock import patch
from pathlib import Path

import docs


class DocumentationContract(unittest.TestCase):
    def setUp(self):
        self.document = '<!-- gt-example: sample -->\n```cytlus\nfn main() {}\n```\n'
        self.examples = [{'id': 'sample', 'files': {'main.cyt': 'sample'},
                          'mode': 'accepted', 'exit': 0, 'stdout': ''}]

    def test_requirements_accept_lf_and_crlf_but_reject_content_changes(self):
        approved = docs.REQUIREMENTS.read_bytes().replace(b'\r\n', b'\n')
        with tempfile.TemporaryDirectory() as temporary:
            requirements = Path(temporary) / 'requirements.md'
            with patch('docs.REQUIREMENTS', requirements):
                for newline in [b'\n', b'\r\n']:
                    requirements.write_bytes(approved.replace(b'\n', newline))
                    with self.subTest(newline=newline):
                        docs.check_requirements()
                    requirements.write_bytes(requirements.read_bytes().replace(b'Holder', b'Changed', 1))
                    with self.subTest(changed=True, newline=newline), self.assertRaisesRegex(ValueError, 'requirements revision changed'):
                        docs.check_requirements()

    def test_inventory_rejects_untested_duplicate_and_relabelled_blocks(self):
        mutations = [
            self.document + '```cytlus\nfn extra() {}\n```\n',
            self.document + '~~~cytlus\nfn extra() {}\n~~~\n',
            self.document + '   ```cytlus\nfn extra() {}\n   ```\n',
            self.document + self.document,
            self.document.replace('```cytlus', '```text'),
            self.document.replace('gt-example: sample', 'gt-example: other'),
            self.document + '<!-- gt-example: orphan -->\n',
        ]
        for document in mutations:
            with self.subTest(document=document), self.assertRaises(ValueError):
                docs.check_inventory(document, self.examples)

    def test_inventory_rejects_fences_inside_markdown_containers(self):
        containers = [('- ', '  '), ('+ ', '  '), ('* ', '  '), ('> ', '> '),
                      ('1. ', '   '), ('2) ', '   '), ('> - ', '>   '),
                      ('- > ', '  > '), ('> 1. ', '>    '), ('1. > - ', '   >   '), ('>>> ', '>>> ')]
        for opening, continuation in containers:
            for fence in ['```', '~~~']:
                block = opening + fence + 'cytlus\n' + continuation + 'fn definitely_broken( {}\n' + continuation + fence + '\n'
                with self.subTest(container=opening, fence=fence), self.assertRaises(ValueError):
                    docs.check_inventory(self.document + block, self.examples)

    def test_inventory_requires_each_module_block_exactly_once(self):
        document = self.document + '<!-- gt-example: support -->\n```cytlus\npub struct X {}\n```\n'
        with self.assertRaises(ValueError):
            docs.check_inventory(document, self.examples)
        self.examples[0]['files']['support.cyt'] = 'support'
        docs.check_inventory(document, self.examples)
        self.examples[0]['files']['duplicate.cyt'] = 'support'
        with self.assertRaises(ValueError):
            docs.check_inventory(document, self.examples)

    def test_oracles_cannot_be_disabled_or_empty(self):
        for field, value in [('mode', 'skip'), ('exit', True), ('stdout', None),
                             ('files', {'../main.cyt': 'sample'})]:
            changed = copy.deepcopy(self.examples)
            changed[0][field] = value
            with self.subTest(field=field), self.assertRaises(ValueError):
                docs.check_inventory(self.document, changed)
        rejected = [{'id': 'sample', 'files': {'main.cyt': 'sample'},
                     'mode': 'rejected', 'diagnostics': []}]
        with self.assertRaises(ValueError):
            docs.check_inventory(self.document, rejected)

    def test_diagnostics_require_exact_file_line_column_and_reason(self):
        directory = Path(tempfile.gettempdir()).resolve()
        example = {'diagnostics': [['main.cyt', 2, 4, 'undefined type name `Missing`']]}
        diagnostic = f'error: undefined type name `Missing`\n --> {directory / "main.cyt"}:2:4\n  |\n'
        docs.check_rejection(example, directory, 1, b'', diagnostic.encode())
        for changed in [diagnostic.replace('main.cyt', 'sibling.cyt'),
                        diagnostic.replace(':2:4', ':3:4'), diagnostic.replace(':2:4', ':2:5'),
                        diagnostic.replace('Missing', 'Other'), diagnostic + diagnostic]:
            with self.subTest(diagnostic=changed), self.assertRaises(ValueError):
                docs.check_rejection(example, directory, 1, b'', changed.encode())
        for code, stdout in [(0, b''), (1, b'int main(void) {}')]:
            with self.assertRaises(ValueError):
                docs.check_rejection(example, directory, code, stdout, diagnostic.encode())

    def test_fixed_runtime_oracle_rejects_wrong_exit_stdout_and_stderr(self):
        example = {'exit': 10, 'stdout': '1\n2\n8\n'}
        docs.check_runtime(example, 10, b'1\n2\n8\n', b'')
        for code, stdout, stderr in [(9, b'1\n2\n8\n', b''),
                                     (10, b'1\n8\n2\n', b''), (10, b'1\n2\n8\n', b'warning')]:
            with self.assertRaises(ValueError):
                docs.check_runtime(example, code, stdout, stderr)

    def test_rejection_requires_every_diagnostic_and_the_reentry_path(self):
        directory = Path('fixture')
        first = f'generic re-entry at {directory / "main.cyt"}:2:5'
        expected = {'diagnostics': [['main.cyt', 2, 5, 'generic re-entry at @main.cyt@:2:5'],
                                    ['other.cyt', 3, 2, 'independent error']]}
        first_block = f'error: {first}\n --> {directory / "main.cyt"}:2:5\n'
        second_block = f'error: independent error\n --> {directory / "other.cyt"}:3:2\n'
        docs.check_rejection(expected, directory, 1, b'', (first_block + second_block).encode())
        for stderr in [first_block, first_block.replace(':2:5', ':1:1', 1) + second_block]:
            with self.assertRaisesRegex(ValueError, 'diagnostic file/line/column/reason mismatch'):
                docs.check_rejection(expected, directory, 1, b'', stderr.encode())

    def test_acceptance_rejects_missing_duplicate_paths_and_symbols(self):
        table = docs.ACCEPTANCE.read_text(encoding='utf-8')
        docs.check_coverage(table)
        for changed in [table.replace('| 1.1 |', '| 1.2 |', 1),
                        table.replace('tests/generic_types_contract.rs::', 'tests/missing.rs::'),
                        table.replace('::generic_declarations_and_nested_type_arguments_parse`', '::missing_test`', 1),
                        '\n'.join(line for line in table.splitlines() if not line.startswith('| 8.4 |'))]:
            with self.subTest(table=changed[:80]), self.assertRaises(ValueError):
                docs.check_coverage(changed)

    def test_process_start_failure_and_timeout_are_recorded_as_failures(self):
        for error, field in [(OSError('missing executable'), 'start_error'),
                             (subprocess.TimeoutExpired(['compiler'], 60, output=b'partial'), 'timed_out')]:
            with self.subTest(field=field), tempfile.TemporaryDirectory() as temporary:
                commands = []
                with patch('docs.subprocess.run', side_effect=error), self.assertRaises(ValueError):
                    docs.run_command(Path(temporary), commands, 'negative', ['compiler'])
                self.assertIsNone(commands[0]['exit'])
                self.assertTrue(commands[0][field])
                self.assertTrue((Path(temporary) / 'commands.json').is_file())


if __name__ == '__main__':
    unittest.main()
