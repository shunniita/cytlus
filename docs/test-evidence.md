# CI evidence archives

CI saves all of `target/test-logs/` on both success and failure as
`test-logs/test-logs.tar.gz` plus `verification.json` in the downloaded artifact ZIP.
Retention is unchanged. Raw stdout/stderr (including empty logs), exit codes,
source snapshots, generated C, binaries and existing hashes remain byte-for-byte.
The archive manifest adds every relative file/directory path, file size, SHA-256,
POSIX permission bits and the checked-out revision (`GITHUB_SHA`, which can be a PR
merge commit). Existing command paths inside JSON remain as recorded on the runner.

The standard PAX tar.gz stores identical contents once and uses tar hardlink entries
for duplicates, including empty files. Python 3.11+ and its standard library are
sufficient. Use the repository's restore tool instead of generic tar extraction:
it writes **independent ordinary files**, checks the complete inventory and hashes,
and preserves executable bits on Linux. Windows does not preserve POSIX modes.
It rejects traversal, absolute/Windows-unsafe paths, case aliases, duplicate or
unexpected entries, symlinks, special files, chained/forward/outside hardlinks,
content mismatches and truncated/corrupt gzip streams. Restore requires a new
(nonexistent) destination and publishes it only after verification.

After downloading and unzipping the artifact, run from a checkout:

```bash
# Linux
python3 tools/test_evidence.py restore /path/to/test-logs.tar.gz target/restored-test-logs
```

```powershell
# Windows (Python 3.11+)
py -3 tools/test_evidence.py restore C:\Downloads\test-logs.tar.gz target/restored-test-logs
```

Keep `verification.json` alongside the archive: it records archive SHA-256, revision,
file count and byte counts. SHA-256 detects damage; it is not a signature or proof
against an attacker replacing both archive and hashes. Restoration never runs binaries.

To pack locally (the output must be outside the source tree):

The containment check resolves parent components and directory links, so an
outside path such as `target/test-logs/../test-evidence/test-logs.tar.gz` is
accepted. An alias pointing inside the source is rejected before packing. An
existing output file symlink is replaced without changing its target.

```bash
python3 tools/test_evidence.py pack target/test-logs target/test-evidence/test-logs.tar.gz --revision "$(git rev-parse HEAD)"
python3 -m unittest discover -s tests -p test_evidence_archive.py -v
```

Packing restores into a temporary directory and compares every path and content
before publishing the archive, then rechecks the original tree for changes.
A packing error leaves the original logs intact. CI falls back to uploading those
raw logs and marks the job failed, rather than silently dropping evidence.
