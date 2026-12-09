"""Archive round trips and rejection of untrusted tar members."""
import contextlib
import importlib.util
import io
import json
import os
from pathlib import Path
import tarfile
import tempfile
import unittest
from unittest import mock
import zipfile

spec = importlib.util.spec_from_file_location('evidence', Path(__file__).parents[1] / 'tools/test_evidence.py')
evidence = importlib.util.module_from_spec(spec)
spec.loader.exec_module(evidence)


class EvidenceTests(unittest.TestCase):
    def setUp(self):
        self.work = tempfile.TemporaryDirectory()
        self.addCleanup(self.work.cleanup)
        self.root = Path(self.work.name)
        self.source = self.root / 'source'
        self.source.mkdir()
        (self.source / '空 directory').mkdir()
        (self.source / 'nested').mkdir()
        for name, data in [('empty.log', b''), ('nested/empty.log', b''),
                           ('stderr.log', b'failure\r\n\x00'), ('stdout.log', b'21\n'),
                           ('nested/生成.c', b'int main(void) {return 0;}\n'),
                           ('binary', bytes(range(256)) * 20),
                           ('nested/copy', bytes(range(256)) * 20),
                           ('Z-upper.log', b'upper'), ('a-lower.log', b'lower'),
                           ('command.json', b'{"exitCode":1,"revision":"abc"}')]:
            (self.source / name).write_bytes(data)
        (self.source / 'binary').chmod(0o755)
        self.archive = self.root / 'evidence.tar.gz'
        with contextlib.redirect_stdout(io.StringIO()):
            evidence.pack(self.source, self.archive, 'abc')

    def test_round_trip_independent_files(self):
        destination = self.root / 'restored'
        evidence.restore(self.archive, destination)
        self.assertEqual(evidence.inventory(self.source), evidence.inventory(destination))
        (destination / 'nested/copy').write_bytes(b'changed')
        self.assertEqual((destination / 'binary').read_bytes(), (self.source / 'binary').read_bytes())
        self.assertFalse(any(p.is_symlink() for p in destination.rglob('*')))
        with tarfile.open(self.archive) as tar:
            self.assertGreaterEqual(sum(m.islnk() for m in tar), 2)

    @unittest.skipUnless(os.name == 'nt', 'requires native Windows paths')
    def test_round_trip_with_long_windows_paths(self):
        prefix = '\\\\?\\'
        root_name = str(self.root)
        extended_root = (prefix + 'UNC\\' + root_name[2:]
                         if root_name.startswith('\\\\') else prefix + root_name)
        with tempfile.TemporaryDirectory(dir=extended_root) as work:
            root = Path(work)
            plain = self.root / root.name
            member = Path('module-' + 'a' * 110) / ('lane-' + 'b' * 100) / 'stdout.log'
            source = root / 'source' / member
            payload = b'long path evidence\n'
            self.assertGreater(len(str(plain / 'source' / member)), 260)
            source.parent.mkdir(parents=True)
            source.write_bytes(payload)

            archive_path = Path('artifacts-' + 'c' * 100) / 'evidence.tar.gz'
            destination = plain / 'restored'
            with contextlib.redirect_stdout(io.StringIO()):
                evidence.pack(plain / 'source', plain / archive_path, 'long-path')
            record = evidence.restore(plain / archive_path, destination)
            self.assertEqual(record['revision'], 'long-path')
            self.assertEqual((root / 'restored' / member).read_bytes(), payload)

    def mutate(self, change):
        with tarfile.open(self.archive) as tar:
            members = [(m, tar.extractfile(m).read() if m.isfile() else None) for m in tar]
        change(members)
        with tarfile.open(self.archive, 'w:gz') as tar:
            for member, data in members:
                if data is not None:
                    member.size = len(data)
                tar.addfile(member, io.BytesIO(data) if data is not None else None)
        destination = self.root / 'bad-restore'
        with self.assertRaises((ValueError, KeyError, OSError, EOFError)):
            evidence.restore(self.archive, destination)
        self.assertFalse(destination.exists())

    def test_symlink_rejected(self):
        def change(members):
            member = next(m for m, _ in members if m.islnk())
            member.type = tarfile.SYMTYPE
            member.linkname = '/tmp/outside'
        self.mutate(change)

    def test_hardlink_traversal_rejected(self):
        self.mutate(lambda members: setattr(next(m for m, _ in members if m.islnk()), 'linkname', '../outside'))

    def test_forward_or_chained_link_rejected(self):
        def change(members):
            links = [m for m, _ in members if m.islnk()]
            links[0].linkname = links[-1].name
        self.mutate(change)

    def test_content_corruption_rejected(self):
        def change(members):
            index = next(i for i, (m, _) in enumerate(members) if m.name == 'logs/binary')
            member, data = members[index]
            members[index] = member, b'x' + data[1:]
        self.mutate(change)

    def test_manifest_traversal_rejected(self):
        def change(members):
            member, data = members[0]
            manifest = json.loads(data)
            manifest['entries'][0]['path'] = '../outside'
            members[0] = member, json.dumps(manifest).encode()
        self.mutate(change)

    def test_unexpected_and_duplicate_members_rejected(self):
        self.mutate(lambda members: members.append(members[1]))

    def test_special_file_rejected(self):
        def change(members):
            member = next(m for m, _ in members if m.islnk())
            member.type = tarfile.FIFOTYPE
        self.mutate(change)

    def test_missing_member_rejected(self):
        self.mutate(lambda members: members.pop())

    def test_hardlink_to_different_content_rejected(self):
        self.mutate(lambda members: setattr(next(m for m, _ in members if m.islnk()), 'linkname', 'logs/command.json'))

    def test_empty_tree_preserved(self):
        empty = self.root / 'empty'
        empty.mkdir()
        with contextlib.redirect_stdout(io.StringIO()):
            evidence.pack(empty, self.archive, 'abc')
        evidence.restore(self.archive, self.root / 'empty-restored')
        self.assertEqual(evidence.inventory(self.root / 'empty-restored'), [])

    def test_truncated_gzip_rejected(self):
        self.archive.write_bytes(self.archive.read_bytes()[:-4])
        with self.assertRaises((EOFError, OSError)):
            evidence.restore(self.archive, self.root / 'bad')
        self.assertFalse((self.root / 'bad').exists())

    def test_existing_destination_untouched(self):
        with self.assertRaises(ValueError):
            evidence.restore(self.archive, self.source)
        self.assertEqual((self.source / 'stdout.log').read_bytes(), b'21\n')

    def test_pack_accepts_parent_components_outside_source(self):
        previous_inventory = evidence.inventory(self.source)
        archives = [self.source / '..' / 'evidence.tar.gz',
                    self.source / '..' / 'new-evidence.tar.gz',
                    self.source / 'missing' / '..' / '..' / 'missing-parent.tar.gz']
        for index, archive in enumerate(archives):
            with self.subTest(archive=archive):
                with contextlib.redirect_stdout(io.StringIO()):
                    evidence.pack(self.source, archive, 'parent-components')
                destination = self.root / f'restored-parent-{index}'
                record = evidence.restore(self.root / archive.name, destination)
                self.assertEqual(record['revision'], 'parent-components')
                self.assertEqual(evidence.inventory(destination), previous_inventory)
                self.assertEqual(evidence.inventory(self.source), previous_inventory)

    def test_pack_rejects_inside_output_with_noncanonical_source(self):
        previous_archive = self.archive.read_bytes()
        previous_inventory = evidence.inventory(self.source)
        source = self.source / 'nested' / '..'
        archive = self.source / 'inside.tar.gz'
        with self.assertRaisesRegex(ValueError, 'archive must be outside source'):
            with contextlib.redirect_stdout(io.StringIO()):
                evidence.pack(source, archive, 'noncanonical-source')
        self.assertFalse(archive.exists())
        self.assertEqual(evidence.inventory(self.source), previous_inventory)
        self.assertEqual(self.archive.read_bytes(), previous_archive)

    def test_pack_rejects_output_parent_link_into_source(self):
        previous_archive = self.archive.read_bytes()
        previous_inventory = evidence.inventory(self.source)
        alias = self.root / 'source-alias'
        alias.symlink_to(self.source, target_is_directory=True)
        archive = alias / 'inside.tar.gz'
        with self.assertRaisesRegex(ValueError, 'archive must be outside source'):
            with contextlib.redirect_stdout(io.StringIO()):
                evidence.pack(self.source, archive, 'linked-parent')
        self.assertFalse(archive.exists())
        self.assertEqual(evidence.inventory(self.source), previous_inventory)
        self.assertEqual(self.archive.read_bytes(), previous_archive)

    def test_pack_replaces_output_link_without_changing_source(self):
        previous_inventory = evidence.inventory(self.source)
        archive = self.root / 'archive-link.tar.gz'
        archive.symlink_to(self.source / 'stdout.log')
        with contextlib.redirect_stdout(io.StringIO()):
            evidence.pack(self.source, archive, 'replaced-link')
        self.assertFalse(archive.is_symlink())
        destination = self.root / 'restored-link'
        record = evidence.restore(archive, destination)
        self.assertEqual(record['revision'], 'replaced-link')
        self.assertEqual(evidence.inventory(destination), previous_inventory)
        self.assertEqual(evidence.inventory(self.source), previous_inventory)

    def test_restore_write_failure_does_not_publish_partial_files(self):
        destination = self.root / 'partial-restore'
        previous_archive = self.archive.read_bytes()
        previous_inventory = evidence.inventory(self.source)
        failure = OSError('injected restore write failure')

        def fail_after_partial_write(source, output):
            output.write(source.read(1))
            output.flush()
            self.assertEqual(Path(output.name).stat().st_size, 1)
            raise failure

        with mock.patch.object(evidence.shutil, 'copyfileobj', side_effect=fail_after_partial_write) as copy:
            with self.assertRaises(OSError) as raised:
                evidence.restore(self.archive, destination)
        copy.assert_called_once()
        self.assertIs(raised.exception, failure)
        self.assertFalse(destination.exists())
        self.assertEqual(list(self.root.glob('.evidence-*')), [])
        self.assertEqual(self.archive.read_bytes(), previous_archive)
        self.assertEqual(evidence.inventory(self.source), previous_inventory)

    def test_restore_final_inventory_mismatch_prevents_publication(self):
        destination = self.root / 'unverified-restore'
        previous_archive = self.archive.read_bytes()
        previous_inventory = evidence.inventory(self.source)
        original_inventory = evidence.inventory

        def corrupt_before_final_inventory(root):
            self.assertEqual(original_inventory(root), previous_inventory)
            # A same-size edit after per-file checks must fail final verification.
            (root / 'stdout.log').write_bytes(b'99\n')
            return original_inventory(root)

        with mock.patch.object(evidence, 'inventory', side_effect=corrupt_before_final_inventory) as verify:
            with self.assertRaisesRegex(ValueError, 'restored inventory mismatch'):
                evidence.restore(self.archive, destination)
        verify.assert_called_once()
        self.assertFalse(destination.exists())
        self.assertEqual(list(self.root.glob('.evidence-*')), [])
        self.assertEqual(self.archive.read_bytes(), previous_archive)
        self.assertEqual(evidence.inventory(self.source), previous_inventory)

    def test_source_link_rejected(self):
        (self.source / 'link').symlink_to(self.source / 'binary')
        with self.assertRaises(ValueError):
            with contextlib.redirect_stdout(io.StringIO()):
                evidence.pack(self.source, self.archive, 'abc')

    def test_source_change_during_pack_prevents_publication(self):
        previous_archive = self.archive.read_bytes()
        original_restore = evidence.restore
        changed_inventory = []

        def change_after_verification(archive, destination):
            result = original_restore(archive, destination)
            # Same-size edits must be detected by content, not just file size.
            (self.source / 'stdout.log').write_bytes(b'99\n')
            changed_inventory[:] = evidence.inventory(self.source)
            return result

        for archive in (self.archive, self.root / 'new-evidence.tar.gz'):
            with self.subTest(existing=archive.exists()):
                (self.source / 'stdout.log').write_bytes(b'21\n')
                output = io.StringIO()
                with mock.patch.object(evidence, 'restore', side_effect=change_after_verification) as verify:
                    with contextlib.redirect_stdout(output):
                        with self.assertRaisesRegex(ValueError, 'source changed during packing'):
                            evidence.pack(self.source, archive, 'new-revision')
                verify.assert_called_once()
                self.assertEqual(evidence.inventory(self.source), changed_inventory)
                self.assertEqual(self.archive.read_bytes(), previous_archive)
                self.assertEqual(archive.exists(), archive == self.archive)
                self.assertEqual(output.getvalue(), '')
                self.assertEqual(list(self.root.glob('.evidence-*')), [])

    def test_candidate_verification_failure_preserves_evidence(self):
        previous_archive = self.archive.read_bytes()
        previous_inventory = evidence.inventory(self.source)
        for archive in (self.archive, self.root / 'new-evidence.tar.gz'):
            with self.subTest(existing=archive.exists()):
                output = io.StringIO()
                with mock.patch.object(evidence, 'restore', side_effect=ValueError('verification failed')) as verify:
                    with contextlib.redirect_stdout(output):
                        with self.assertRaisesRegex(ValueError, 'verification failed'):
                            evidence.pack(self.source, archive, 'new-revision')
                verify.assert_called_once()
                self.assertEqual(evidence.inventory(self.source), previous_inventory)
                self.assertEqual(self.archive.read_bytes(), previous_archive)
                self.assertEqual(archive.exists(), archive == self.archive)
                self.assertEqual(output.getvalue(), '')
                self.assertEqual(list(self.root.glob('.evidence-*')), [])

    def test_portable_path_validation(self):
        for name in ['/abs', '../x', 'a//b', 'a\\b', 'C:/x', 'NUL.txt', 'NUL .txt', 'CONIN$', 'COM¹.log', 'a.', 'a ', 'a\x00b']:
            with self.subTest(name=name), self.assertRaises(ValueError):
                evidence.safe_path(name)
        with self.assertRaises(ValueError):
            evidence.validate_entries([{'path': 'A', 'kind': 'directory'}, {'path': 'a', 'kind': 'directory'}])

    def test_duplicates_do_not_reread_gzip_payload(self):
        reads = []
        original = tarfile.TarFile.extractfile

        def tracked(tar, member):
            reads.append(member.name)
            return original(tar, member)

        with mock.patch.object(tarfile.TarFile, 'extractfile', tracked):
            evidence.restore(self.archive, self.root / 'restored-once')
        self.assertEqual(len(reads), len(set(reads)))
        self.assertNotIn('logs/nested/copy', reads)
        self.assertNotIn('logs/nested/empty.log', reads)

    def test_repeated_binary_size_comparison(self):
        binary = bytes(range(256)) * 1024
        for i in range(100):
            (self.source / f'copy-{i}').write_bytes(binary)
        original = self.root / 'original.zip'
        with zipfile.ZipFile(original, 'w', compression=zipfile.ZIP_DEFLATED) as archive:
            for path in self.source.rglob('*'):
                if path.is_file():
                    archive.write(path, path.relative_to(self.source))
        with contextlib.redirect_stdout(io.StringIO()):
            evidence.pack(self.source, self.archive, 'abc')
        self.assertLess(self.archive.stat().st_size, original.stat().st_size // 5)
        print(f'Fixture ZIP={original.stat().st_size} tar.gz={self.archive.stat().st_size}')


if __name__ == '__main__':
    unittest.main()
