"""Report spec.json records that no longer describe their artifacts.

Run from the repository root:

    python tests/check_spec_records.py [--strict]

Two findings are reported:

- an artifact whose current content no longer has its recorded approval hash
- a spec whose tasks.md has every task checked while its phase still says tasks-generated

Records are approval history, so this script only reports. It exits non-zero only with --strict.
"""
import hashlib
import json
import re
import sys
from pathlib import Path

SPECS = Path(__file__).resolve().parents[1] / ".kiro/specs"
MISSING_HASH = object()


def digests(path, basis):
    original = path.read_bytes().decode("utf-8")
    text = original.replace("\r\n", "\n")
    normalized = text.replace("- [x]", "- [ ]")
    candidates = {normalized if basis and "checkbox" in basis.lower() else text}
    if not basis:
        # Some older approval records hash the Windows working copy.
        candidates.add(original)
        candidates.add(normalized)
        candidates.add(text.replace("\n", "\r\n"))
    return {hashlib.sha256(candidate.encode()).hexdigest() for candidate in candidates}


def main():
    hash_findings, phase_findings = [], []
    for spec in sorted(SPECS.glob("*/spec.json")):
        data = json.loads(spec.read_text(encoding="utf-8"))
        for phase, record in (data.get("approvals") or {}).items():
            if not isinstance(record, dict):
                continue
            # Older records can preserve an approval hash alongside a later artifact hash.
            recorded_hash = record.get("recorded_artifact_sha256", MISSING_HASH)
            recorded_hash = record.get("approved_artifact_sha256", recorded_hash)
            recorded_hash = record.get("artifact_sha256", recorded_hash)
            if recorded_hash is MISSING_HASH:
                continue
            path = spec.parent / record.get("artifact_path", f"{phase}.md")
            basis = record.get("artifact_hash_basis", data.get("artifact_hash_basis"))
            if not path.exists() or recorded_hash not in digests(path, basis):
                hash_findings.append(f"{spec.parent.name}/{path.name}")
        tasks = spec.parent / "tasks.md"
        if data.get("phase") == "tasks-generated" and tasks.exists():
            text = tasks.read_text(encoding="utf-8")
            if "- [x]" in text and not re.search(r"^\s*- \[ \]", text, re.M):
                phase_findings.append(spec.parent.name)
    for name in hash_findings:
        print(f"hash differs from record: {name}")
    for name in phase_findings:
        print(f"all tasks checked but phase is tasks-generated: {name}")
    print(f"{len(hash_findings)} hash findings, {len(phase_findings)} phase findings")
    return 1 if "--strict" in sys.argv and (hash_findings or phase_findings) else 0


if __name__ == "__main__":
    sys.exit(main())
